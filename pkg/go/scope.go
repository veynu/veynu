package veynu

import (
	"fmt"
	"reflect"
	"runtime"
	"slices"
	"sync/atomic"
	"weak"
)

type scope struct{ inner snapshot }

type entry struct {
	active atomic.Bool
	value  any
}

type inner struct {
	services, changes map[reflect.Type]weak.Pointer[entry]
	links             []*link
}

func (d *inner) service(key reflect.Type) weak.Pointer[entry] {
	if len(d.changes) != 0 {
		if p, ok := d.changes[key]; ok {
			return p
		}
	}
	return d.services[key]
}

type link struct {
	target weak.Pointer[scope]
	count  int
	active atomic.Bool
}

func resolve(p weak.Pointer[entry]) *entry {
	e := p.Value()
	if e == nil || !e.active.Load() {
		return nil
	}
	return e
}

func (c Context) provide(key reflect.Type, value any) (Disposable, error) {
	if !c.lifetime.lockActive() {
		return Disposable{}, ErrContextInactive
	}
	defer c.lifetime.mu.Unlock()
	s := c.scope
	data := s.inner.lock()
	defer s.inner.unlock()
	if resolve(data.service(key)) != nil {
		return Disposable{}, fmt.Errorf("%w: %v", ErrDuplicateService, key)
	}
	e := &entry{value: value}
	e.active.Store(true)
	p := weak.Make(e)
	s.inner.put(key, p)
	owner := weak.Make(s)
	return c.lifetime.add(slot{kind: slotEffect, effect: func() {
		s := owner.Value()
		if s != nil {
			s.inner.lock()
			defer s.inner.unlock()
		}
		e.active.Store(false)
		if s != nil {
			s.inner.remove(key, p)
		}
	}}), nil
}

func (s *scope) lookup(key reflect.Type) (*entry, error) {
	if s == nil {
		return nil, nil
	}
	return s.inner.read().lookup(key)
}

func (data *inner) lookup(key reflect.Type) (*entry, error) {
retry:
	var via *link
	found := resolve(data.service(key))
	for _, l := range data.links {
		target := l.target.Value()
		if target == nil {
			continue
		}
		e := resolve(target.inner.read().service(key))
		if e == nil || !l.active.Load() {
			continue
		}
		if found != nil && found.active.Load() {
			if e == found {
				continue
			}
			if via != nil && !via.active.Load() {
				goto retry
			}
			return nil, fmt.Errorf("%w: %v", ErrDuplicateService, key)
		}
		found, via = e, l
	}
	return found, nil
}

// Extend imports a snapshot of source's local registrations into the scope
// of c. It skips links and later additions. Imported references are weak
// and expire when the original registration ends. Importing the same entry
// twice has no effect.
//
// Extend returns [ErrContextInactive] if c is inactive or [ErrDuplicateService]
// without importing anything if distinct local entries share a declared type.
func (c Context) Extend(source Context) error {
	defer runtime.KeepAlive(source)
	if !c.lifetime.lockActive() {
		return ErrContextInactive
	}
	defer c.lifetime.mu.Unlock()
	s := c.scope
	if source.scope == nil || source.scope == s {
		return nil
	}
	src := source.scope.inner.read()
	return s.inner.extend(src)
}

func (s *snapshot) extend(src *inner) error {
	sets := [...]map[reflect.Type]weak.Pointer[entry]{src.services, src.changes}
	data := s.lock()
	defer s.unlock()
	if data.services == nil && !s.servicesShared {
		s.data.services = src.liveServices(0)
		return nil
	}
	for _, services := range sets {
		for key, p := range services {
			current := data.service(key)
			if p == current || resolve(p) == nil {
				continue
			}
			if resolve(current) != nil {
				return fmt.Errorf("%w: %v", ErrDuplicateService, key)
			}
		}
	}
	sweep := !s.servicesShared && len(data.services) >= max(8, s.nextSweep)
	for _, services := range sets {
		for key, p := range services {
			if p != data.service(key) && resolve(p) != nil {
				if sweep {
					s.sweep()
					sweep = false
				}
				s.put(key, p)
			}
		}
	}
	return nil
}

// Join links the scope of c to the scope of other for live lookup. Lookups
// see changes in other but do not follow its links. They report conflicts
// for the same type at lookup time. The link holds a weak reference to the
// target scope.
//
// Each call registers a separate handle on c. The link lasts until the last
// registration ends or the target scope disappears. Joining the same scope
// or a zero context has no effect on lookup. Join returns [ErrContextInactive]
// if c is inactive.
func (c Context) Join(other Context) (Disposable, error) {
	defer runtime.KeepAlive(other)
	if !c.lifetime.lockActive() {
		return Disposable{}, ErrContextInactive
	}
	defer c.lifetime.mu.Unlock()
	if other.scope == nil || c.scope == other.scope {
		return c.lifetime.add(slot{kind: slotEffect}), nil
	}
	owner, target := weak.Make(c.scope), weak.Make(other.scope)
	c.scope.changeLink(target, 1)
	return c.lifetime.add(slot{kind: slotEffect, effect: func() {
		if s := owner.Value(); s != nil {
			s.changeLink(target, -1)
		}
	}}), nil
}

func (s *scope) changeLink(target weak.Pointer[scope], delta int) {
	data := s.inner.lock()
	defer s.inner.unlock()
	for i, l := range data.links {
		if l.target == target {
			l.count += delta
			if l.count == 0 {
				l.active.Store(false)
				links := s.inner.writableLinks()
				data.links = slices.Delete(links, i, i+1)
			}
			return
		}
	}
	l := &link{target: target, count: 1}
	l.active.Store(true)
	data.links = append(s.inner.writableLinks(), l)
}
