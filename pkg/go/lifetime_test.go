package veynu

import (
	"runtime"
	"slices"
	"testing"
)

func assertInactive(t *testing.T, c Context) {
	t.Helper()
	_, err := c.Child()
	check(t, err, ErrContextInactive)
	_, err = c.Isolate()
	check(t, err, ErrContextInactive)
	_, err = c.Fork()
	check(t, err, ErrContextInactive)
	_, err = c.Join(New())
	check(t, err, ErrContextInactive)
	check(t, c.Extend(New()), ErrContextInactive)
	_, err = config.Provide(c, 1)
	check(t, err, ErrContextInactive)
	_, err = c.Effect(func() {})
	check(t, err, ErrContextInactive)
	_, err = c.EffectWith(func(Disposable) func() { t.Fatal("inactive setup"); return nil })
	check(t, err, ErrContextInactive)
}

func TestState(t *testing.T) {
	for _, tc := range []struct {
		state            State
		name             string
		active, disposed bool
	}{
		{Active, "Active", true, false},
		{Disposing, "Disposing", false, false},
		{Disposed, "Disposed", false, true},
		{State(42), "State(42)", false, false},
	} {
		if tc.state.String() != tc.name || tc.state.IsActive() != tc.active || tc.state.IsDisposed() != tc.disposed {
			t.Errorf("state %d: got %q, active=%t, disposed=%t", tc.state, tc.state.String(), tc.state.IsActive(), tc.state.IsDisposed())
		}
	}
}

func TestDisposalOrder(t *testing.T) {
	c := New()
	var order []int
	push := func(c Context, n int) { must(c.Effect(func() { order = append(order, n) })) }
	push(c, 1)
	child := must(c.Child())
	push(child, 2)
	push(child, 3)
	push(c, 4)
	detached := must(c.Isolate())
	push(detached, 5)
	check(t, detached.Dispose(), nil)
	push(c, 6)
	check(t, c.Dispose(), nil)
	check(t, c.Dispose(), nil)
	if !slices.Equal(order, []int{5, 6, 4, 3, 2, 1}) || !child.IsDisposed() {
		t.Fatal(order)
	}
	assertInactive(t, c)
}

func TestStaleDisposable(t *testing.T) {
	c := New()
	defer runtime.KeepAlive(c)
	n := 0
	d := must(c.Effect(func() { n++ }))
	copy := d
	check(t, d.Dispose(), nil)
	next := must(c.Effect(func() { n++ }))
	check(t, copy.Dispose(), nil)
	if n != 1 || !copy.IsDisposed() || next.IsDisposed() {
		t.Fatal("stale handle")
	}
	check(t, c.Dispose(), nil)
	check(t, next.Dispose(), nil)
	if n != 2 || !next.IsDisposed() {
		t.Fatal(n)
	}
}

func expectPanic(t *testing.T, f func()) {
	t.Helper()
	defer func() {
		if v := recover(); v != "boom" {
			t.Fatalf("panic = %v", v)
		}
	}()
	f()
}

func TestCleanupPanic(t *testing.T) {
	c := New()
	n := 0
	last := must(c.Effect(func() { n++ }))
	d := must(c.Effect(func() { panic("boom") }))
	expectPanic(t, func() { c.Dispose() })
	if c.State() != Disposing || !d.IsDisposed() || n != 0 {
		t.Fatal("panic state")
	}
	check(t, last.Dispose(), ErrContextBusy)
	check(t, c.Dispose(), nil)
	if !c.IsDisposed() || n != 1 {
		t.Fatal("retry")
	}
}

func TestSelfCancel(t *testing.T) {
	c := New()
	n := 0
	d := must(c.EffectWith(func(d Disposable) func() {
		if d.IsDisposed() {
			t.Fatal("pending")
		}
		check(t, d.Dispose(), nil)
		check(t, d.Dispose(), nil)
		return func() {
			if !d.IsDisposed() {
				t.Fatal("cancelled")
			}
			n++
		}
	}))
	if !d.IsDisposed() || n != 1 {
		t.Fatal(n)
	}
	check(t, c.Dispose(), nil)
	if n != 1 {
		t.Fatal(n)
	}
}

func TestSetupPanic(t *testing.T) {
	c := New()
	var escaped Disposable
	expectPanic(t, func() { c.EffectWith(func(d Disposable) func() { escaped = d; panic("boom") }) })
	next := must(c.Effect(nil))
	check(t, escaped.Dispose(), nil)
	if !escaped.IsDisposed() || next.IsDisposed() {
		t.Fatal("slot reuse")
	}
	check(t, c.Dispose(), nil)
}

func TestImmediateCleanupPanic(t *testing.T) {
	c := New()
	expectPanic(t, func() {
		c.EffectWith(func(d Disposable) func() {
			check(t, c.Dispose(), ErrContextBusy)
			return func() { check(t, c.Dispose(), ErrContextBusy); panic("boom") }
		})
	})
	check(t, c.Dispose(), nil)
}
