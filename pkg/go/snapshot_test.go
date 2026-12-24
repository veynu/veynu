package veynu

import (
	"reflect"
	"runtime"

	"testing"
)

func TestPublishedReadSurvivesConcurrentWrite(t *testing.T) {
	c := New()
	defer runtime.KeepAlive(c)
	must(c.Provide(true))
	c.scope.inner.read()
	d := must(c.Provide(1))
	old := c.scope.inner.read()
	p := old.service(reflect.TypeFor[int]())
	original := resolve(p)
	if original == nil {
		t.Fatal("missing original service")
	}
	defer runtime.KeepAlive(original)
	done := make(chan error, 1)
	go func() {
		if err := d.Dispose(); err != nil {
			done <- err
			return
		}
		_, err := c.Provide(2)
		done <- err
	}()
	check(t, waitFor(t, done), nil)
	current := c.scope.inner.read()
	if old.service(reflect.TypeFor[int]()) != p || len(old.changes) != 1 || resolve(p) != nil {
		t.Fatal("old snapshot must retain the inactive entry")
	}
	if current == old || current.service(reflect.TypeFor[int]()) == p || must(c.Require[int]()) != 2 {
		t.Fatal("replacement not published")
	}
}

func paddingType(i int) reflect.Type { return reflect.ArrayOf(i, reflect.TypeFor[byte]()) }

func TestIncrementalCompaction(t *testing.T) {
	c := New()
	defer runtime.KeepAlive(c)
	c.scope.inner.read()
	var handles [8]Disposable
	handles[0] = must(c.Provide(0))
	for i := range handles[1:] {
		handles[i+1] = must(c.provide(paddingType(i), nil))
	}
	base := c.scope.inner.read()
	if len(base.services) != len(handles) || len(base.changes) != 0 {
		t.Fatal("pending additions not compacted")
	}
	imported := must(c.Fork())
	defer runtime.KeepAlive(imported)
	if must(imported.Require[int]()) != 0 {
		t.Fatal("missing original import")
	}
	check(t, handles[0].Dispose(), nil)
	must(c.Provide(42))
	for _, d := range handles[1:] {
		check(t, d.Dispose(), nil)
	}
	current := c.scope.inner.read()
	if len(current.services) != 1 || len(current.changes) != 0 || must(c.Require[int]()) != 42 {
		t.Fatal("removal compaction lost replacement")
	}
	if must(imported.Has[int]()) {
		t.Fatal("stale int")
	}
	for i := range handles[1:] {
		key := paddingType(i)
		if must(imported.scope.lookup(key)) != nil || must(c.scope.lookup(key)) != nil {
			t.Fatal("stale service", key)
		}
	}
}

func TestExtendPrunesExpiredImports(t *testing.T) {
	for _, published := range []bool{false, true} {
		dest, live := New(), New()
		defer runtime.KeepAlive(live)
		defer runtime.KeepAlive(dest)
		must(live.Provide(42))
		check(t, dest.Extend(live), nil)
		must(dest.Provide(true))
		var old *inner
		if published {
			old = dest.scope.inner.read()
		}
		for i := range 1000 {
			src := New()
			must(src.provide(paddingType(i), nil))
			check(t, dest.Extend(src), nil)
			check(t, src.Dispose(), nil)
		}
		current := dest.scope.inner.read()
		keys := len(current.services) + len(current.changes)
		t.Logf("published=%t retained %d keys including two live services", published, keys)
		if keys > 10 || must(dest.Require[int]()) != 42 || !must(dest.Require[bool]()) {
			t.Fatal("unexpected retained services", keys)
		}
		if old != nil && (len(old.services) != 2 || len(old.changes) != 0 || old.service(reflect.TypeFor[int]()) != current.service(reflect.TypeFor[int]()) || old.service(reflect.TypeFor[bool]()) != current.service(reflect.TypeFor[bool]())) {
			t.Fatal("published snapshot changed")
		}
	}
}
