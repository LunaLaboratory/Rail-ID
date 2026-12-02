package railid

import (
	"runtime"
	"testing"
)

func BenchmarkGenerateV4(b *testing.B) {
	b.SetBytes(V4EncodedLen)
	b.ReportAllocs()
	runtime.GC()
	var before runtime.MemStats
	runtime.ReadMemStats(&before)
	for i := 0; i < b.N; i++ {
		if _, err := GenerateV4(OSOnly); err != nil {
			b.Fatal(err)
		}
	}
	var after runtime.MemStats
	runtime.ReadMemStats(&after)
	b.ReportMetric(float64(after.NumGC-before.NumGC)/float64(b.N), "gc/op")
}

func BenchmarkGenerateV1(b *testing.B) {
	b.SetBytes(EncodedLen)
	b.ReportAllocs()
	runtime.GC()
	var before runtime.MemStats
	runtime.ReadMemStats(&before)
	for i := 0; i < b.N; i++ {
		if _, err := Generate(OSOnly); err != nil {
			b.Fatal(err)
		}
	}
	var after runtime.MemStats
	runtime.ReadMemStats(&after)
	b.ReportMetric(float64(after.NumGC-before.NumGC)/float64(b.N), "gc/op")
}

func BenchmarkGenerateManyEncoded1M(b *testing.B) {
	b.SetBytes(32_000_000)
	b.ReportAllocs()
	runtime.GC()
	var before runtime.MemStats
	runtime.ReadMemStats(&before)
	for i := 0; i < b.N; i++ {
		data, err := GenerateManyEncoded(OSOnly, 1_000_000)
		if err != nil {
			b.Fatal(err)
		}
		if len(data) != 32_000_000 {
			b.Fatalf("unexpected length %d", len(data))
		}
	}
	var after runtime.MemStats
	runtime.ReadMemStats(&after)
	b.ReportMetric(float64(after.NumGC-before.NumGC)/float64(b.N), "gc/op")
}
