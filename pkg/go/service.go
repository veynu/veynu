package veynu

import (
	"fmt"
	"reflect"
	"runtime"
)

type box[T any] struct{ value T }

// Provide registers value in the scope of c for the lifetime of c or until
// the returned handle is disposed. It returns [ErrContextInactive] if c is
// inactive or [ErrDuplicateService] if a local registration has the same
// declared type T. Specify an interface as T to register an implementation
// under that interface. Provide copies value by assignment.
func (c Context) Provide[T any](value T) (Disposable, error) {
	return c.provide(reflect.TypeFor[T](), box[T]{value})
}

// Get searches the local scope and directly joined scopes even after disposal.
// It copies T by assignment, so copies may share underlying data.
// Get returns the registered value, true, and nil for an exact match of T,
// including a registered nil. A missing registration for T yields the
// zero value of T, false, and nil. Conflicting registrations yield the zero
// value, false, and [ErrDuplicateService].
func (c Context) Get[T any]() (T, bool, error) {
	defer runtime.KeepAlive(c)
	e, err := c.scope.lookup(reflect.TypeFor[T]())
	if e == nil {
		var zero T
		return zero, false, err
	}
	b, ok := e.value.(box[T])
	return b.value, ok, nil
}

// Has reports whether [Context.Get] would find a value, including nil.
// It returns [ErrDuplicateService] for conflicting registrations.
func (c Context) Has[T any]() (bool, error) {
	defer runtime.KeepAlive(c)
	e, err := c.scope.lookup(reflect.TypeFor[T]())
	return e != nil, err
}

// Require returns the value from [Context.Get] or [ErrMissingService] for
// a missing registration for T. It preserves [ErrDuplicateService].
func (c Context) Require[T any]() (T, error) {
	v, ok, err := c.Get[T]()
	if !ok && err == nil {
		err = fmt.Errorf("%w: %v", ErrMissingService, reflect.TypeFor[T]())
	}
	return v, err
}
