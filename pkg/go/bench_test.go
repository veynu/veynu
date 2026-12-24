package veynu

import (
	"fmt"
	"testing"
)

func BenchmarkGet(b *testing.B) {
	const key = Service[int]("bench")
	provider := New()
	defer provider.Dispose()
	if _, err := key.Provide(provider, 1); err != nil {
		b.Fatal(err)
	}

	bench := func(name string, ctx Context) {
		b.Run(name+"/Serial", func(b *testing.B) {
			b.ReportAllocs()
			for b.Loop() {
				if v, ok, err := key.Get(ctx); err != nil || !ok || v != 1 {
					b.Fatalf("Get = (%d, %t, %v)", v, ok, err)
				}
			}
		})
		b.Run(name+"/Parallel", func(b *testing.B) {
			b.ReportAllocs()
			b.RunParallel(func(pb *testing.PB) {
				for pb.Next() {
					if v, ok, err := key.Get(ctx); err != nil || !ok || v != 1 {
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
	for i := range count {
		key := Service[int](fmt.Sprintf("resident-%d", i))
		if _, err := key.Provide(ctx, i); err != nil {
			b.Fatal(err)
		}
	}
	return ctx
}

func provideDispose(ctx Context, key Service[int]) error {
	d, err := key.Provide(ctx, 1)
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
	key := Service[T]("bench")
	ctx := New()
	defer ctx.Dispose()
	var value T
	if _, err := key.Provide(ctx, value); err != nil {
		b.Fatal(err)
	}
	b.ReportAllocs()
	for b.Loop() {
		if ok, err := key.Has(ctx); err != nil || !ok {
			b.Fatalf("Has = (%t, %v)", ok, err)
		}
	}
}

func BenchmarkProvideDispose(b *testing.B) {
	ctx := benchmarkContext(b, 0)
	b.ReportAllocs()
	for b.Loop() {
		if err := provideDispose(ctx, "transient"); err != nil {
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
	batch := func(ctx Context, key Service[int]) error {
		for range 99 {
			if v, ok, err := Service[int]("resident-1").Get(ctx); err != nil || !ok || v != 1 {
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
					if err := batch(ctx, "transient"); err != nil {
						b.Fatal(err)
					}
				}
			})
			b.Run("Parallel", func(b *testing.B) {
				ctx := benchmarkContext(b, count)
				b.ReportAllocs()
				b.ResetTimer()
				b.RunParallel(func(pb *testing.PB) {
					key := Service[int](fmt.Sprintf("transient-%p", pb))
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
