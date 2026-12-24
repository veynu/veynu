package veynu

import (
	"errors"
	"runtime"
	"testing"
	"unsafe"
)

const config Service[int] = "config"
const marker Service[bool] = "marker"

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
	d := must(config.Provide(a, 1))
	must(config.Provide(b, 2))
	if clone != a || a == b || must(config.Require(clone)) != 1 || must(config.Require(b)) != 2 {
		t.Fatal("root identity or lookup")
	}
	_, err := config.Provide(clone, 3)
	check(t, err, ErrDuplicateService)
	if err.Error() != `veynu: duplicate service: "config"` {
		t.Fatal(err)
	}
	check(t, d.Dispose(), nil)
	if must(config.Has(a)) || !must(config.Has(b)) {
		t.Fatal("unregistration")
	}
	_, err = config.Require(a)
	check(t, err, ErrMissingService)
	if err.Error() != `veynu: missing service: "config"` {
		t.Fatal(err)
	}
}

func TestChildIsolateFork(t *testing.T) {
	c := New()
	must(config.Provide(c, 1))
	child := must(c.Child())
	isolated := must(c.Isolate())
	fork := must(c.Fork())
	must(marker.Provide(child, true))
	if child == c || !must(marker.Has(c)) || must(marker.Has(fork)) || must(config.Has(isolated)) || must(config.Require(fork)) != 1 {
		t.Fatal("scope visibility")
	}
	check(t, child.Dispose(), nil)
	if must(marker.Has(c)) || !must(config.Has(child)) {
		t.Fatal("child cleanup or disposed lookup")
	}
	check(t, c.Dispose(), nil)
	if !isolated.IsDisposed() || !fork.IsDisposed() || must(config.Has(fork)) {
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
	must(marker.Provide(c, true))
	d := must(config.Provide(b, 1))
	if must(marker.Has(a)) || !must(marker.Has(b)) || must(config.Require(a)) != 1 || must(config.Has(must(a.Fork()))) {
		t.Fatal("direct scope visibility")
	}
	check(t, first.Dispose(), nil)
	if !must(config.Has(a)) {
		t.Fatal("lost repeated link")
	}
	check(t, a.Extend(b), nil)
	check(t, a.Extend(b), nil)
	check(t, a.Extend(a), nil)
	if must(config.Require(a)) != 1 || must(marker.Has(a)) {
		t.Fatal("snapshot identity")
	}
	check(t, d.Dispose(), nil)
	must(config.Provide(b, 2))
	if must(config.Require(a)) != 2 {
		t.Fatal("live link")
	}
	local := must(config.Provide(a, 3))
	_, err := config.Has(a)
	check(t, err, ErrDuplicateService)
	check(t, again.Dispose(), nil)
	if must(config.Require(a)) != 3 {
		t.Fatal("unlink")
	}
	check(t, local.Dispose(), nil)
	if must(config.Has(a)) {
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
	must(config.Provide(a, 1))
	must(config.Provide(b, 2))
	must(marker.Provide(b, true))
	check(t, a.Extend(b), ErrDuplicateService)
	if must(marker.Has(a)) || must(config.Require(a)) != 1 || !must(marker.Has(b)) {
		t.Fatal("partial extend")
	}
}

func TestDeclaredType(t *testing.T) {
	c := New()
	const anyConfig Service[any] = "config"
	d := must(anyConfig.Provide(c, 1))
	if must(config.Has(c)) || must(anyConfig.Require(c)) != 1 {
		t.Fatal("dynamic type matched")
	}
	_, err := config.Provide(c, 2)
	check(t, err, ErrDuplicateService)
	check(t, d.Dispose(), nil)
	must(anyConfig.Provide(c, nil))
	if v, ok, err := anyConfig.Get(c); v != nil || !ok || err != nil {
		t.Fatal(v, ok, err)
	}
	other := New()
	defer runtime.KeepAlive(other)
	must(config.Provide(other, 1))
	must(c.Join(other))
	_, err = config.Require(c)
	check(t, err, ErrDuplicateService)
	check(t, other.Dispose(), nil)
	if must(config.Has(c)) {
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
		handle = must(config.Provide(target, 1))
		must(target.Effect(func() { t.Error("GC ran cleanup") }))
		must(viewer.Join(target))
		check(t, snapshot.Extend(target), nil)
		if !must(config.Has(viewer)) || !must(config.Has(snapshot)) {
			t.Fatal("target missing")
		}
	}()
	for range 10 {
		runtime.GC()
		if _, ok := w.Upgrade(); !ok && handle.IsDisposed() && !must(config.Has(viewer)) && !must(config.Has(snapshot)) {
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
	must(config.Provide(target, 7))
	if must(config.Require(owner)) != 7 {
		t.Fatal("shared link missing")
	}
	check(t, child.Dispose(), nil)
	if !link.IsDisposed() || must(config.Has(owner)) || !must(config.Has(target)) {
		t.Fatal("shared link cleanup")
	}
}

func TestZeroValues(t *testing.T) {
	var c Context
	var d Disposable
	if unsafe.Sizeof(c) != 2*unsafe.Sizeof(uintptr(0)) || !c.IsDisposed() || c.IsActive() || !d.IsDisposed() || must(config.Has(c)) {
		t.Fatal("zero values or context size")
	}
	if _, ok := c.Downgrade().Upgrade(); ok {
		t.Fatal("zero upgrade")
	}
	check(t, c.Dispose(), nil)
	check(t, d.Dispose(), nil)
	_, err := config.Require(c)
	check(t, err, ErrMissingService)
	assertInactive(t, c)
}
