// Package veynu manages services keyed by declared type and cleanup across
// nested lifetimes.
package veynu

import (
	"runtime"
	"weak"
)

// Context pairs a scope for service lookup with a lifetime that owns
// registrations and child lifetimes. Copies share both. The zero Context
// has an empty scope and reports [Disposed].
//
// Context methods are safe for concurrent use. Callers must synchronize
// access to shared service values and any state their callbacks share.
//
// Call [Context.Dispose] to run cleanup. Garbage collection runs no callbacks.
// When relying on weak references, call [runtime.KeepAlive] on the owning
// Context after the last operation that needs it.
type Context struct {
	scope    *scope
	lifetime *lifetime
}

// WeakContext holds weak references to a scope and lifetime. Its zero value
// cannot upgrade.
type WeakContext struct {
	scope    weak.Pointer[scope]
	lifetime weak.Pointer[lifetime]
}

// New returns an active root context with an empty scope.
func New() Context { return Context{&scope{}, &lifetime{}} }

// Downgrade returns a [WeakContext] that keeps neither part of c alive.
func (c Context) Downgrade() WeakContext {
	return WeakContext{weak.Make(c.scope), weak.Make(c.lifetime)}
}

// Upgrade returns the context and true if both its scope and lifetime
// are still available, even after disposal. Otherwise it returns the
// zero [Context] and false.
func (w WeakContext) Upgrade() (Context, bool) {
	c := Context{w.scope.Value(), w.lifetime.Value()}
	if c.scope == nil || c.lifetime == nil {
		return Context{}, false
	}
	return c, true
}

// State returns a snapshot of the lifetime state.
func (c Context) State() State {
	if c.lifetime == nil {
		return Disposed
	}
	c.lifetime.mu.Lock()
	defer c.lifetime.mu.Unlock()
	return c.lifetime.state
}

// IsActive reports whether c can accept new registrations and children.
func (c Context) IsActive() bool { return c.State().IsActive() }

// IsDisposed reports whether disposal has finished.
func (c Context) IsDisposed() bool { return c.State().IsDisposed() }

// Child creates a child lifetime that shares the scope of c. Disposing c
// disposes the child. It returns [ErrContextInactive] if c is inactive.
func (c Context) Child() (Context, error) { return c.child(c.scope) }

// Isolate creates a child lifetime with an empty, independent scope.
// It returns [ErrContextInactive] if c is inactive.
func (c Context) Isolate() (Context, error) { return c.child(&scope{}) }

func (c Context) child(s *scope) (Context, error) {
	if !c.lifetime.lockActive() {
		return Context{}, ErrContextInactive
	}
	defer c.lifetime.mu.Unlock()
	child := &lifetime{}
	child.parent = c.lifetime.add(slot{kind: slotChild, child: child})
	return Context{s, child}, nil
}

// Fork creates an isolated child and imports a snapshot of the scope of c
// with [Context.Extend]. It returns [ErrContextInactive] if c is inactive.
func (c Context) Fork() (Context, error) {
	child, err := c.Isolate()
	if err != nil {
		return Context{}, err
	}
	if err = child.Extend(c); err != nil {
		return Context{}, err
	}
	return child, nil
}

// Dispose closes the lifetime to new registrations and disposes children
// and registrations in reverse order. A nil result means all registered
// setup and cleanup in this lifetime and its descendants have finished.
// Further calls return nil. Other lifetimes may still provide services in
// the same scope.
//
// When Dispose reaches a pending registration, it cancels the registration
// without interrupting setup. If setup or cleanup is still running when
// Dispose reaches it, including on reentry, Dispose returns [ErrContextBusy]
// without waiting. Retry after the callback returns.
//
// A cleanup panic propagates after removal of the registration. After
// recovery, call Dispose again to finish the remaining work.
func (c Context) Dispose() error {
	defer runtime.KeepAlive(c)
	if c.lifetime == nil {
		return nil
	}
	return c.lifetime.dispose()
}
