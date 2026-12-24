package veynu

import (
	"runtime"
	"sync"
	"testing"
	"time"
)

func waitFor[T any](t *testing.T, ch <-chan T) T {
	t.Helper()
	select {
	case v := <-ch:
		return v
	case <-time.After(5 * time.Second):
		t.Fatal("timeout")
		panic("unreachable")
	}
}

func TestConcurrentRegistration(t *testing.T) {
	c := New()
	defer runtime.KeepAlive(c)
	start := make(chan struct{})
	results := make(chan error, 16)
	for i := range cap(results) {
		go func() { <-start; _, err := config.Provide(c, i); results <- err }()
	}
	close(start)
	wins := 0
	for range cap(results) {
		if err := waitFor(t, results); err == nil {
			wins++
		} else {
			check(t, err, ErrDuplicateService)
		}
	}
	if wins != 1 || !must(config.Has(c)) {
		t.Fatal(wins)
	}
}

func TestRunningCleanup(t *testing.T) {
	for _, mode := range []string{"parent", "child", "handle"} {
		t.Run(mode, func(t *testing.T) {
			parent := New()
			child := must(parent.Child())
			started, release := make(chan struct{}), make(chan struct{})
			done := make(chan error, 1)
			d := must(child.EffectWith(func(self Disposable) func() {
				return func() {
					close(started)
					<-release
					done <- self.Dispose()
				}
			}))
			run := parent.Dispose
			if mode == "child" {
				run = child.Dispose
			} else if mode == "handle" {
				run = d.Dispose
			}
			result := make(chan error, 1)
			go func() { result <- run() }()
			waitFor(t, started)
			if d.IsDisposed() {
				t.Fatal("running handle marked disposed")
			}
			check(t, d.Dispose(), ErrContextBusy)
			check(t, parent.Dispose(), ErrContextBusy)
			check(t, child.Dispose(), ErrContextBusy)
			if parent.State() != Disposing || child.State() != Disposing {
				t.Fatal("disposal state")
			}
			assertInactive(t, child)
			close(release)
			check(t, waitFor(t, done), ErrContextBusy)
			check(t, waitFor(t, result), nil)
			check(t, parent.Dispose(), nil)
			if !d.IsDisposed() || !parent.IsDisposed() || !child.IsDisposed() {
				t.Fatal("retry")
			}
		})
	}
}

func TestPendingAndImmediateCleanup(t *testing.T) {
	c := New()
	started := make(chan Disposable)
	resume := make(chan struct{})
	cleaning := make(chan struct{})
	finish := make(chan struct{})
	done := make(chan error, 1)
	go func() {
		_, err := c.EffectWith(func(d Disposable) func() { started <- d; <-resume; return func() { close(cleaning); <-finish } })
		done <- err
	}()
	d := waitFor(t, started)
	check(t, c.Dispose(), ErrContextBusy)
	if !d.IsDisposed() || c.State() != Disposing {
		t.Fatal("pending cancellation")
	}
	check(t, d.Dispose(), nil)
	close(resume)
	waitFor(t, cleaning)
	check(t, c.Dispose(), ErrContextBusy)
	close(finish)
	check(t, waitFor(t, done), nil)
	check(t, c.Dispose(), nil)
}

func TestCleanupReentry(t *testing.T) {
	c := New()
	defer runtime.KeepAlive(c)
	result := make(chan error, 3)
	d := must(c.EffectWith(func(d Disposable) func() {
		return func() {
			runtime.GC()
			result <- d.Dispose()
			result <- c.Dispose()
		}
	}))
	go func() { result <- d.Dispose() }()
	check(t, waitFor(t, result), ErrContextBusy)
	check(t, waitFor(t, result), ErrContextBusy)
	check(t, waitFor(t, result), nil)
	check(t, c.Dispose(), nil)
}

func TestParentRetriesAfterConcurrentChildTeardown(t *testing.T) {
	parent := New()
	defer runtime.KeepAlive(parent)
	events := make(chan string, 4)
	must(parent.Effect(func() { events <- "parent-first" }))
	child := must(parent.Child())
	defer runtime.KeepAlive(child)
	started, release := make(chan struct{}), make(chan struct{})
	resume := sync.OnceFunc(func() { close(release) })
	defer resume()
	must(child.Effect(func() { close(started); <-release; events <- "child" }))
	must(parent.Effect(func() { events <- "parent-last" }))
	done := make(chan error, 1)
	go func() { done <- child.Dispose() }()
	waitFor(t, started)
	check(t, parent.Dispose(), ErrContextBusy)
	if parent.State() != Disposing || child.State() != Disposing || len(events) != 1 || <-events != "parent-last" {
		t.Fatal("parent did not stop at busy child")
	}
	resume()
	check(t, waitFor(t, done), nil)
	check(t, parent.Dispose(), nil)
	if !child.IsDisposed() || !parent.IsDisposed() || len(events) != 2 || <-events != "child" || <-events != "parent-first" {
		t.Fatal("retry cleanup order")
	}
}

func TestReciprocalExtend(t *testing.T) {
	a, b := New(), New()
	defer runtime.KeepAlive(a)
	defer runtime.KeepAlive(b)
	must(config.Provide(a, 1))
	must(marker.Provide(b, true))
	start := make(chan struct{})
	done := make(chan error, 2)
	go func() { <-start; done <- a.Extend(b) }()
	go func() { <-start; done <- b.Extend(a) }()
	close(start)
	for range 2 {
		check(t, waitFor(t, done), nil)
	}
	for _, c := range []Context{a, b} {
		if must(config.Require(c)) != 1 || !must(marker.Require(c)) {
			t.Fatal("missing extended service")
		}
	}
}

func TestUnregisterAcrossViews(t *testing.T) {
	source, viewer := New(), New()
	defer runtime.KeepAlive(source)
	defer runtime.KeepAlive(viewer)
	d := must(config.Provide(source, 1))
	must(viewer.Join(source))
	snapshot := must(source.Fork())
	var wg sync.WaitGroup
	for range 8 {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for range 100 {
				link := must(viewer.Join(source))
				_, _, err := config.Get(viewer)
				check(t, err, nil)
				check(t, link.Dispose(), nil)
			}
		}()
	}
	check(t, d.Dispose(), nil)
	wg.Wait()
	for _, c := range []Context{source, viewer, snapshot} {
		if must(config.Has(c)) {
			t.Fatal("stale entry")
		}
	}
}

func TestLookupAfterFinalUnlink(t *testing.T) {
	viewer, target := New(), New()
	defer runtime.KeepAlive(viewer)
	defer runtime.KeepAlive(target)
	must(marker.Provide(viewer, true))
	first := must(viewer.Join(target))
	old := viewer.scope.inner.read()
	second := must(viewer.Join(target))
	check(t, first.Dispose(), nil)
	must(config.Provide(target, 1))
	if must(old.lookup(string(config))) == nil {
		t.Fatal("remaining join lost")
	}
	check(t, second.Dispose(), nil)
	must(marker.Provide(target, false))
	const late Service[int] = "late"
	must(late.Provide(target, 2))
	if must(old.lookup(string(late))) != nil {
		t.Fatal("registration after unlink visible through old snapshot")
	}
	must(viewer.Join(target))
	if must(old.lookup(string(config))) != nil || must(old.lookup(string(marker))) != resolve(old.service(string(marker))) {
		t.Fatal("removed link visible through old snapshot")
	}
	if must(config.Require(viewer)) != 1 {
		t.Fatal("rejoin lost")
	}
	_, _, err := marker.Get(viewer)
	check(t, err, ErrDuplicateService)
}
