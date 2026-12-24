package veynu

import (
	"fmt"
	"reflect"
	"runtime"
	"sync/atomic"
	"testing"
)

func BenchmarkGet(b *testing.B) {
	provider := New()
	defer provider.Dispose()
	if _, err := provider.Provide(1); err != nil {
		b.Fatal(err)
	}

	bench := func(name string, ctx Context) {
		b.Run(name+"/Serial", func(b *testing.B) {
			b.ReportAllocs()
			for b.Loop() {
				if v, ok, err := ctx.Get[int](); err != nil || !ok || v != 1 {
					b.Fatalf("Get = (%d, %t, %v)", v, ok, err)
				}
			}
		})
		b.Run(name+"/Parallel", func(b *testing.B) {
			b.ReportAllocs()
			b.RunParallel(func(pb *testing.PB) {
				for pb.Next() {
					if v, ok, err := ctx.Get[int](); err != nil || !ok || v != 1 {
						b.Errorf("Get = (%d, %t, %v)", v, ok, err)
						return
					}
				}
			})
		})
	}
	bench("Local", provider)

	consumer := New()
	defer consumer.Dispose()
	if _, err := consumer.Join(provider); err != nil {
		b.Fatal(err)
	}
	bench("Joined", consumer)
}

func benchmarkContext(b *testing.B, count int) Context {
	ctx := New()
	b.Cleanup(func() {
		if err := ctx.Dispose(); err != nil {
			b.Error(err)
		}
	})
	if count > 0 {
		if _, err := ctx.Provide(1); err != nil {
			b.Fatal(err)
		}
	}
	for i := 1; i < count; i++ {
		if _, err := ctx.provide(paddingType(i), nil); err != nil {
			b.Fatal(err)
		}
	}
	return ctx
}

type transient int

func provideDispose(ctx Context, key reflect.Type) error {
	var d Disposable
	var err error
	if key == nil {
		d, err = ctx.Provide(transient(1))
	} else {
		d, err = ctx.provide(key, box[transient]{1})
	}
	if err != nil {
		return err
	}
	return d.Dispose()
}

func BenchmarkHas(b *testing.B) {
	b.Run("Small", benchmarkHas[int])
	b.Run("Large", benchmarkHas[[4096]byte])
}

func benchmarkHas[T any](b *testing.B) {
	ctx := New()
	defer ctx.Dispose()
	var value T
	if _, err := ctx.Provide(value); err != nil {
		b.Fatal(err)
	}
	b.ReportAllocs()
	for b.Loop() {
		if ok, err := ctx.Has[T](); err != nil || !ok {
			b.Fatalf("Has = (%t, %v)", ok, err)
		}
	}
}

func BenchmarkProvideDispose(b *testing.B) {
	ctx := benchmarkContext(b, 0)
	b.ReportAllocs()
	for b.Loop() {
		if err := provideDispose(ctx, nil); err != nil {
			b.Fatal(err)
		}
	}
}

func BenchmarkExtend(b *testing.B) {
	for _, count := range []int{1, 64, 1024} {
		b.Run(fmt.Sprint(count), func(b *testing.B) {
			source := benchmarkContext(b, count)
			b.ReportAllocs()
			for b.Loop() {
				target := New()
				err := target.Extend(source)
				if disposeErr := target.Dispose(); disposeErr != nil {
					b.Fatal(disposeErr)
				}
				if err != nil {
					b.Fatal(err)
				}
			}
		})
	}
}

func BenchmarkFork(b *testing.B) {
	for _, count := range []int{1, 64, 1024} {
		b.Run(fmt.Sprint(count), func(b *testing.B) {
			source := benchmarkContext(b, count)
			b.ReportAllocs()
			for b.Loop() {
				child, err := source.Fork()
				if err != nil {
					b.Fatal(err)
				}
				if err := child.Dispose(); err != nil {
					b.Fatal(err)
				}
			}
		})
	}
}

func BenchmarkMixed(b *testing.B) {
	batch := func(ctx Context, key reflect.Type) error {
		for range 99 {
			if v, ok, err := ctx.Get[int](); err != nil || !ok || v != 1 {
				return fmt.Errorf("Get = (%d, %t, %v)", v, ok, err)
			}
		}
		return provideDispose(ctx, key)
	}
	for _, count := range []int{64, 1024} {
		b.Run(fmt.Sprint(count), func(b *testing.B) {
			b.Run("Serial", func(b *testing.B) {
				ctx := benchmarkContext(b, count)
				b.ReportAllocs()
				for b.Loop() {
					if err := batch(ctx, nil); err != nil {
						b.Fatal(err)
					}
				}
			})
			b.Run("Parallel", func(b *testing.B) {
				ctx := benchmarkContext(b, count)
				b.ReportAllocs()
				keys := make([]reflect.Type, runtime.GOMAXPROCS(0))
				for i := range keys {
					keys[i] = reflect.ArrayOf(i, reflect.TypeFor[transient]())
				}
				var worker atomic.Int64
				b.ResetTimer()
				b.RunParallel(func(pb *testing.PB) {
					key := keys[worker.Add(1)-1]
					for pb.Next() {
						if err := batch(ctx, key); err != nil {
							b.Error(err)
							return
						}
					}
				})
			})
		})
	}
}
