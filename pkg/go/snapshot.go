package veynu

import (
	"maps"
	"reflect"
	"slices"
	"sync"
	"sync/atomic"
	"weak"
)

type snapshot struct {
	mu                                         sync.Mutex
	data                                       inner
	cache                                      atomic.Pointer[inner]
	servicesShared, changesShared, linksShared bool
	removed, nextSweep                         int
}

func (s *snapshot) read() *inner {
	if data := s.cache.Load(); data != nil {
		return data
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if data := s.cache.Load(); data != nil {
		return data
	}
	data := s.data
	s.servicesShared, s.changesShared, s.linksShared = true, true, true
	s.cache.Store(&data)
	return &data
}

func (s *snapshot) writableChanges() map[reflect.Type]weak.Pointer[entry] {
	if s.changesShared {
		s.cache.Store(nil)
		s.data.changes = maps.Clone(s.data.changes)
		s.changesShared = false
	}
	if s.data.changes == nil {
		s.data.changes = make(map[reflect.Type]weak.Pointer[entry])
	}
	return s.data.changes
}

func (s *snapshot) put(key reflect.Type, p weak.Pointer[entry]) {
	if s.servicesShared {
		s.writableChanges()[key] = p
		if len(s.data.changes) >= min(64, max(8, len(s.data.services)/4)) {
			s.compact()
		}
		return
	}
	if s.data.services == nil {
		s.data.services = make(map[reflect.Type]weak.Pointer[entry])
	}
	s.data.services[key] = p
}

func (s *snapshot) remove(key reflect.Type, p weak.Pointer[entry]) {
	if s.data.changes[key] == p {
		if len(s.data.changes) == 1 && s.changesShared {
			s.cache.Store(nil)
			s.data.changes = nil
		} else {
			delete(s.writableChanges(), key)
		}
	} else if s.data.services[key] == p {
		if !s.servicesShared {
			delete(s.data.services, key)
			return
		}
		s.removed++
		if s.removed >= max(8, len(s.data.services)/4) {
			s.compact()
		}
	}
}

func (d *inner) liveServices(removed int) map[reflect.Type]weak.Pointer[entry] {
	n := len(d.services) - removed + len(d.changes)
	if n == 0 {
		return nil
	}
	services := make(map[reflect.Type]weak.Pointer[entry], n)
	for _, set := range [...]map[reflect.Type]weak.Pointer[entry]{d.services, d.changes} {
		for key, p := range set {
			if resolve(p) != nil {
				services[key] = p
			}
		}
	}
	return services
}

func (s *snapshot) compact() {
	services := s.data.liveServices(s.removed)
	s.cache.Store(nil)
	s.data.services, s.data.changes = services, nil
	s.servicesShared, s.changesShared = false, false
	s.removed, s.nextSweep = 0, 2*len(services)
}

func (s *snapshot) sweep() {
	maps.DeleteFunc(s.data.services, func(_ reflect.Type, p weak.Pointer[entry]) bool {
		return resolve(p) == nil
	})
	s.nextSweep = 2 * len(s.data.services)
}

func (s *snapshot) lock() *inner {
	s.mu.Lock()
	return &s.data
}

func (s *snapshot) unlock() { s.mu.Unlock() }

func (s *snapshot) writableLinks() []*link {
	if s.linksShared {
		s.cache.Store(nil)
		s.data.links = slices.Clone(s.data.links)
		s.linksShared = false
	}
	return s.data.links
}
