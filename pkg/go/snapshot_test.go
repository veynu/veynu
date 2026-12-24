package veynu

import (
	"runtime"
	"strconv"
	"testing"
)

func TestPublishedReadSurvivesConcurrentWrite(t *testing.T) {
	c := New()
	defer runtime.KeepAlive(c)
	must(marker.Provide(c, true))
	c.scope.inner.read()
	d := must(config.Provide(c, 1))
	old := c.scope.inner.read()
	p := old.service(string(config))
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
		_, err := config.Provide(c, 2)
		done <- err
	}()
	check(t, waitFor(t, done), nil)
	current := c.scope.inner.read()
	if old.service(string(config)) != p || len(old.changes) != 1 || resolve(p) != nil {
		t.Fatal("old snapshot must retain the inactive entry")
	}
	if current == old || current.service(string(config)) == p || must(config.Require(c)) != 2 {
		t.Fatal("replacement not published")
	}
}

func TestIncrementalCompaction(t *testing.T) {
	c := New()
	defer runtime.KeepAlive(c)
	c.scope.inner.read()
	var handles [8]Disposable
	for i := range handles {
		handles[i] = must(Service[int](strconv.Itoa(i)).Provide(c, i))
	}
	base := c.scope.inner.read()
	if len(base.services) != len(handles) || len(base.changes) != 0 {
		t.Fatal("pending additions not compacted")
	}
	imported := must(c.Fork())
	defer runtime.KeepAlive(imported)
	const key Service[int] = "0"
	if must(key.Require(imported)) != 0 {
		t.Fatal("missing original import")
	}
	check(t, handles[0].Dispose(), nil)
	must(key.Provide(c, 42))
	for _, d := range handles[1:] {
		check(t, d.Dispose(), nil)
	}
	current := c.scope.inner.read()
	if len(current.services) != 1 || len(current.changes) != 0 || must(key.Require(c)) != 42 {
		t.Fatal("removal compaction lost replacement")
	}
	for i := range handles {
		name := Service[int](strconv.Itoa(i))
		if must(name.Has(imported)) || (i != 0 && must(name.Has(c))) {
			t.Fatal("stale service", name)
		}
	}
}

func TestExtendPrunesExpiredImports(t *testing.T) {
	for _, published := range []bool{false, true} {
		dest, live := New(), New()
		defer runtime.KeepAlive(live)
		defer runtime.KeepAlive(dest)
		must(config.Provide(live, 42))
		check(t, dest.Extend(live), nil)
		must(marker.Provide(dest, true))
		var old *inner
		if published {
			old = dest.scope.inner.read()
		}
		for i := range 1000 {
			src := New()
			must(Service[int](strconv.Itoa(i)).Provide(src, i))
			check(t, dest.Extend(src), nil)
			check(t, src.Dispose(), nil)
		}
		current := dest.scope.inner.read()
		keys := len(current.services) + len(current.changes)
		t.Logf("published=%t retained %d keys including two live services", published, keys)
		if keys > 10 || must(config.Require(dest)) != 42 || !must(marker.Require(dest)) {
			t.Fatal("unexpected retained services", keys)
		}
		if old != nil && (len(old.services) != 2 || len(old.changes) != 0 || old.service(string(config)) != current.service(string(config)) || old.service(string(marker)) != current.service(string(marker))) {
			t.Fatal("published snapshot changed")
		}
	}
}
