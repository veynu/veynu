package veynu

import "errors"

// Use [errors.Is] to match these errors. Service errors include the name.
var (
	// ErrDuplicateService indicates distinct registrations with the same name.
	ErrDuplicateService = errors.New("veynu: duplicate service")
	// ErrMissingService indicates that [Service.Require] found no exact match.
	ErrMissingService = errors.New("veynu: missing service")
	// ErrContextInactive indicates that the lifetime has begun or finished disposal.
	ErrContextInactive = errors.New("veynu: context inactive")
	// ErrContextBusy indicates that disposal cannot proceed until other work finishes.
	ErrContextBusy = errors.New("veynu: context busy")
)
