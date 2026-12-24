package veynu

import (
	"fmt"
	"runtime"
	"sync"
	"weak"

	"github.com/veynu/trexa/pkg/go"
)

// State describes a lifetime. Its zero value is [Active].
type State uint8

const (
	// Active means the lifetime accepts registrations and children.
	Active State = iota
	// Disposing means disposal has started and work remains.
	Disposing
	// Disposed means disposal has finished.
	Disposed
)

// IsActive reports whether s is [Active].
func (s State) IsActive() bool { return s == Active }

// IsDisposed reports whether s is [Disposed].
func (s State) IsDisposed() bool { return s == Disposed }

// String returns the state name or State(n) for an unknown value n.
func (s State) String() string {
	switch s {
	case Active:
		return "Active"
	case Disposing:
		return "Disposing"
	case Disposed:
		return "Disposed"
	default:
		return fmt.Sprintf("State(%d)", s)
	}
}

type lifetime struct {
	mu     sync.Mutex
	state  State
	parent Disposable
	slots  trexa.FastList[slot]
}

type slotKind uint8

const (
	slotChild slotKind = iota
	slotEffect
	slotPending
	slotCancelled
	slotCleaning
)

type slot struct {
	kind   slotKind
	child  *lifetime
	effect func()
}

// Disposable is a weak handle to one registration. Copies refer to the same
// registration and are safe for concurrent use. The zero value is disposed.
type Disposable struct {
	lifetime weak.Pointer[lifetime]
	key      trexa.Key
}

func (l *lifetime) lockActive() bool {
	if l == nil {
		return false
	}
	l.mu.Lock()
	if !l.state.IsActive() {
		l.mu.Unlock()
		return false
	}
	return true
}

func (l *lifetime) add(s slot) Disposable {
	return Disposable{weak.Make(l), l.slots.PushBack(s)}
}

// Effect registers cleanup on c and returns a handle for early disposal.
// A nil cleanup does nothing. An inactive c returns [ErrContextInactive].
func (c Context) Effect(cleanup func()) (Disposable, error) {
	if !c.lifetime.lockActive() {
		return Disposable{}, ErrContextInactive
	}
	defer c.lifetime.mu.Unlock()
	return c.lifetime.add(slot{kind: slotEffect, effect: cleanup}), nil
}

// EffectWith reserves a place in the disposal order before calling setup
// with its handle. It returns [ErrContextInactive] without calling setup
// if c is inactive. Setup and cleanup run without the lifetime lock.
//
// Disposing the handle during setup cancels the registration but lets setup
// finish. If cancelled or if disposal of c has begun, EffectWith runs the
// returned cleanup, if any, before returning the handle and nil. A panic in
// setup or immediate cleanup releases the reservation and propagates.
func (c Context) EffectWith(setup func(Disposable) func()) (Disposable, error) {
	defer runtime.KeepAlive(c)
	l := c.lifetime
	if !l.lockActive() {
		return Disposable{}, ErrContextInactive
	}
	d := l.add(slot{kind: slotPending})
	l.mu.Unlock()
	committed := false
	defer func() {
		if !committed {
			l.remove(d.key)
		}
	}()
	cleanup := setup(d)
	l.mu.Lock()
	s, _ := l.slots.Get(d.key)
	if l.state.IsActive() && s.kind == slotPending {
		l.slots.Set(d.key, slot{kind: slotEffect, effect: cleanup})
		committed = true
		l.mu.Unlock()
	} else {
		l.slots.Set(d.key, slot{kind: slotCancelled})
		l.mu.Unlock()
		if cleanup != nil {
			cleanup()
		}
	}
	return d, nil
}

// IsDisposed reports whether the registration is cancelled, removed, or
// no longer reachable through the handle. It reports false during ordinary
// cleanup and true during cleanup after cancellation.
func (d Disposable) IsDisposed() bool {
	l := d.lifetime.Value()
	if l == nil {
		return true
	}
	l.mu.Lock()
	defer l.mu.Unlock()
	s, ok := l.slots.Get(d.key)
	return !ok || s.kind == slotCancelled
}

// Dispose cancels a pending registration without interrupting setup or runs
// the committed cleanup once. It returns nil for a missing or cancelled
// registration, even while immediate cleanup after cancellation is running.
//
// Dispose returns [ErrContextBusy] if the committed cleanup is running or
// if the lifetime has begun disposal and that cleanup has yet to run.
// A cleanup panic propagates after removal of the registration.
func (d Disposable) Dispose() error {
	l := d.lifetime.Value()
	if l == nil {
		return nil
	}
	l.mu.Lock()
	s, ok := l.slots.Get(d.key)
	if !ok {
		l.mu.Unlock()
		return nil
	}
	switch s.kind {
	case slotCancelled, slotChild:
	case slotPending:
		l.slots.Set(d.key, slot{kind: slotCancelled})
	case slotEffect:
		if l.state.IsActive() {
			l.run(d.key, s.effect)
			return nil
		}
		fallthrough
	case slotCleaning:
		l.mu.Unlock()
		return ErrContextBusy
	}
	l.mu.Unlock()
	return nil
}

func (l *lifetime) remove(key trexa.Key) {
	l.mu.Lock()
	l.slots.Delete(key)
	l.mu.Unlock()
}

func (l *lifetime) run(key trexa.Key, cleanup func()) {
	l.slots.Set(key, slot{kind: slotCleaning})
	l.mu.Unlock()
	defer l.remove(key)
	if cleanup != nil {
		cleanup()
	}
}

func (l *lifetime) dispose() error {
	for {
		l.mu.Lock()
		if l.state.IsDisposed() {
			l.mu.Unlock()
			return nil
		}
		l.state = Disposing
		key := l.slots.BackKey()
		s, ok := l.slots.Get(key)
		if !ok {
			parent := l.parent.lifetime.Value()
			if parent != nil {
				parent.mu.Lock()
				parent.slots.Delete(l.parent.key)
			}
			l.state = Disposed
			if parent != nil {
				parent.mu.Unlock()
			}
			l.mu.Unlock()
			return nil
		}
		switch s.kind {
		case slotChild:
			l.mu.Unlock()
			if err := s.child.dispose(); err != nil {
				return err
			}
		case slotEffect:
			l.run(key, s.effect)
		case slotPending:
			l.slots.Set(key, slot{kind: slotCancelled})
			fallthrough
		case slotCancelled, slotCleaning:
			l.mu.Unlock()
			return ErrContextBusy
		}
	}
}
