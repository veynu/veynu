package veynu

import (
	"errors"
	"runtime"
	"testing"
	"unsafe"
)

func must[T any](v T, err error) T {
	if err != nil {
		panic(err)
	}
	return v
}

func check(t *testing.T, err, want error) {
	t.Helper()
	if !errors.Is(err, want) {
		t.Fatalf("got %v, want %v", err, want)
	}
}

func TestRootsAndRegistration(t *testing.T) {
	a, b := New(), New()
	clone := a
	d := must(a.Provide(1))
	must(b.Provide(2))
	if clone != a || a == b || must(clone.Require[int]()) != 1 || must(b.Require[int]()) != 2 {
		t.Fatal("root identity or lookup")
	}
	_, err := clone.Provide(3)
	check(t, err, ErrDuplicateService)
	if err.Error() != `veynu: duplicate service: int` {
		t.Fatal(err)
	}
	check(t, d.Dispose(), nil)
	if must(a.Has[int]()) || !must(b.Has[int]()) {
		t.Fatal("unregistration")
	}
	_, err = a.Require[int]()
	check(t, err, ErrMissingService)
	if err.Error() != `veynu: missing service: int` {
		t.Fatal(err)
	}
}

func TestChildIsolateFork(t *testing.T) {
	c := New()
	must(c.Provide(1))
	child := must(c.Child())
	isolated := must(c.Isolate())
	fork := must(c.Fork())
	must(child.Provide(true))
	if child == c || !must(c.Has[bool]()) || must(fork.Has[bool]()) || must(isolated.Has[int]()) || must(fork.Require[int]()) != 1 {
		t.Fatal("scope visibility")
	}
	check(t, child.Dispose(), nil)
	if must(c.Has[bool]()) || !must(child.Has[int]()) {
		t.Fatal("child cleanup or disposed lookup")
	}
	check(t, c.Dispose(), nil)
	if !isolated.IsDisposed() || !fork.IsDisposed() || must(fork.Has[int]()) {
		t.Fatal("parent cleanup")
	}
}

func TestJoinAndExtend(t *testing.T) {
	a, b, c := New(), New(), New()
	defer runtime.KeepAlive(b)
	defer runtime.KeepAlive(c)
	self := must(a.Join(a))
	first := must(a.Join(b))
	again := must(a.Join(b))
	must(b.Join(c))
	must(c.Provide(true))
	d := must(b.Provide(1))
	if must(a.Has[bool]()) || !must(b.Has[bool]()) || must(a.Require[int]()) != 1 || must(must(a.Fork()).Has[int]()) {
		t.Fatal("direct scope visibility")
	}
	check(t, first.Dispose(), nil)
	if !must(a.Has[int]()) {
		t.Fatal("lost repeated link")
	}
	check(t, a.Extend(b), nil)
	check(t, a.Extend(b), nil)
	check(t, a.Extend(a), nil)
	if must(a.Require[int]()) != 1 || must(a.Has[bool]()) {
		t.Fatal("snapshot identity")
	}
	check(t, d.Dispose(), nil)
	must(b.Provide(2))
	if must(a.Require[int]()) != 2 {
		t.Fatal("live link")
	}
	local := must(a.Provide(3))
	_, err := a.Has[int]()
	check(t, err, ErrDuplicateService)
	check(t, again.Dispose(), nil)
	if must(a.Require[int]()) != 3 {
		t.Fatal("unlink")
	}
	check(t, local.Dispose(), nil)
	if must(a.Has[int]()) {
		t.Fatal("snapshot followed replacement")
	}
	check(t, a.Dispose(), nil)
	if !self.IsDisposed() {
		t.Fatal("self link")
	}
}

func TestExtendConflict(t *testing.T) {
	a, b := New(), New()
	defer runtime.KeepAlive(b)
	must(a.Provide(1))
	must(b.Provide(2))
	must(b.Provide(true))
	check(t, a.Extend(b), ErrDuplicateService)
	if must(a.Has[bool]()) || must(a.Require[int]()) != 1 || !must(b.Has[bool]()) {
		t.Fatal("partial extend")
	}
}

func TestDeclaredType(t *testing.T) {
	c := New()
	d := must(c.Provide[any](1))
	if must(c.Has[int]()) || must(c.Require[any]()) != 1 {
		t.Fatal("dynamic type matched")
	}
	must(c.Provide(2))
	_, err := c.Provide(3)
	check(t, err, ErrDuplicateService)
	check(t, d.Dispose(), nil)
	must(c.Provide((*int)(nil)))
	if v, ok, err := c.Get[*int](); v != nil || !ok || err != nil {
		t.Fatal(v, ok, err)
	}
	must(c.Provide[any](nil))
	if v, ok, err := c.Get[any](); v != nil || !ok || err != nil {
		t.Fatal(v, ok, err)
	}
	other := New()
	defer runtime.KeepAlive(other)
	must(other.Provide(1))
	must(c.Join(other))
	_, err = c.Require[int]()
	check(t, err, ErrDuplicateService)
	check(t, other.Dispose(), nil)
	if must(c.Require[int]()) != 2 || !must(c.Has[any]()) {
		t.Fatal("wrong type")
	}
}

func TestWeakOwnership(t *testing.T) {
	c := New()
	defer runtime.KeepAlive(c)
	w := c.Downgrade()
	if v, ok := w.Upgrade(); !ok || v != c {
		t.Fatal("upgrade")
	}
	check(t, c.Dispose(), nil)
	if v, ok := w.Upgrade(); !ok || !v.IsDisposed() {
		t.Fatal("disposed upgrade")
	}
	viewer := New()
	snapshot := New()
	defer runtime.KeepAlive(viewer)
	defer runtime.KeepAlive(snapshot)
	var handle Disposable
	func() {
		target := New()
		defer runtime.KeepAlive(target)
		w = target.Downgrade()
		handle = must(target.Provide(1))
		must(target.Effect(func() { t.Error("GC ran cleanup") }))
		must(viewer.Join(target))
		check(t, snapshot.Extend(target), nil)
		if !must(viewer.Has[int]()) || !must(snapshot.Has[int]()) {
			t.Fatal("target missing")
		}
	}()
	for range 10 {
		runtime.GC()
		if _, ok := w.Upgrade(); !ok && handle.IsDisposed() && !must(viewer.Has[int]()) && !must(snapshot.Has[int]()) {
			return
		}
	}
	t.Fatal("weak references retained target")
}

func TestCallbackKeepsContextAlive(t *testing.T) {
	c := New()
	w := c.Downgrade()
	verify := func() {
		runtime.GC()
		if _, ok := w.Upgrade(); !ok {
			t.Fatal("context collected during callback")
		}
	}
	must(c.EffectWith(func(Disposable) func() { verify(); return verify }))
	check(t, c.Dispose(), nil)
}

func TestSharedScopeLinkOwner(t *testing.T) {
	owner, target := New(), New()
	defer runtime.KeepAlive(target)
	child := must(owner.Child())
	link := must(child.Join(target))
	must(target.Provide(7))
	if must(owner.Require[int]()) != 7 {
		t.Fatal("shared link missing")
	}
	check(t, child.Dispose(), nil)
	if !link.IsDisposed() || must(owner.Has[int]()) || !must(target.Has[int]()) {
		t.Fatal("shared link cleanup")
	}
}

func TestZeroValues(t *testing.T) {
	var c Context
	var d Disposable
	if unsafe.Sizeof(c) != 2*unsafe.Sizeof(uintptr(0)) || !c.IsDisposed() || c.IsActive() || !d.IsDisposed() || must(c.Has[int]()) {
		t.Fatal("zero values or context size")
	}
	if _, ok := c.Downgrade().Upgrade(); ok {
		t.Fatal("zero upgrade")
	}
	check(t, c.Dispose(), nil)
	check(t, d.Dispose(), nil)
	_, err := c.Require[int]()
	check(t, err, ErrMissingService)
	assertInactive(t, c)
}
