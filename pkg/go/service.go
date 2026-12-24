package veynu

import (
	"fmt"
	"runtime"
)

// Service names a service of type T. The empty string is a valid name.
// Lookup checks the local scope and directly joined scopes for distinct
// registrations with the same name before checking for an exact match of T.
// Lookup works even after context disposal. Concurrent calls are safe.
// Provide and Get copy T by assignment, so copies may share underlying data.
type Service[T any] string

type box[T any] struct{ value T }

// Provide registers value in the scope of c for the lifetime of c or until
// the returned handle is disposed. It returns [ErrContextInactive] if c is
// inactive or [ErrDuplicateService] if a local registration has the same
// name, regardless of type.
func (name Service[T]) Provide(c Context, value T) (Disposable, error) {
	return c.provide(string(name), box[T]{value})
}

// Get returns the registered value, true, and nil for an exact match of T,
// including a registered nil. A missing name or type mismatch yields the
// zero value of T, false, and nil. Conflicting registrations yield the zero
// value, false, and [ErrDuplicateService].
func (name Service[T]) Get(c Context) (T, bool, error) {
	defer runtime.KeepAlive(c)
	e, err := c.scope.lookup(string(name))
	if e == nil {
		var zero T
		return zero, false, err
	}
	b, ok := e.value.(box[T])
	return b.value, ok, nil
}

// Has reports whether [Service.Get] would find a value, including nil.
// It returns [ErrDuplicateService] for conflicting registrations.
func (name Service[T]) Has(c Context) (bool, error) {
	defer runtime.KeepAlive(c)
	e, err := c.scope.lookup(string(name))
	if e == nil {
		return false, err
	}
	_, ok := e.value.(box[T])
	return ok, nil
}

// Require returns the value from [Service.Get] or [ErrMissingService] for
// a missing name or type mismatch. It preserves [ErrDuplicateService].
func (name Service[T]) Require(c Context) (T, error) {
	v, ok, err := name.Get(c)
	if !ok && err == nil {
		err = fmt.Errorf("%w: %q", ErrMissingService, string(name))
	}
	return v, err
}
