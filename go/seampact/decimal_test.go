package seampact

import (
	"math"
	"math/big"
	"testing"
)

var (
	multipleDivisors = []string{
		"1", "2", "3", "7", "10", "0.1", "0.01", "0.5", "0.25", "1.5", "1e-7", "1e-18", "1e-19", "5e-324", "1e18", "1e19",
		"1e300", "9223372036854775807", "9223372036854775808", "0.000000000000000003", "123456789.123456789", "1/3",
	}
	multipleDoubles = []float64{
		0, math.Copysign(0, -1), 1, -1, 1.5, 0.1, 0.3, -0.3, 0.35, 0.30000000000000004, 1e-7, 3e-7, 1e18, 1e19, 1e21, 1e22, 1e300,
		-1e300, 5e-324, math.MaxFloat64, 1 << 53, 9007199254740993, 9223372036854775807, 123456789.123456789, 4.35, 1.1,
	}
	multipleIntegers = []int64{0, 1, -1, 2, 3, 10, 21, 1e18, 1<<53 + 1, math.MaxInt64, math.MaxInt64 - 1, -math.MaxInt64, math.MinInt64}
)

func requireExactMultiple[T int64 | float64](t *testing.T, number T, divisor string) {
	t.Helper()

	exactDivisor, _ := new(big.Rat).SetString(divisor)
	want := isExactMultiple(number, exactDivisor)

	if got := MultipleOf[T](divisor).holds(number); got != want {
		t.Errorf("%v is a multiple of %s: got %t, want %t", number, divisor, got, want)
	}
}

func TestMultipleOf_AnswersAsTheExactWay(t *testing.T) {
	t.Parallel()

	for _, divisor := range multipleDivisors {
		for _, number := range multipleDoubles {
			requireExactMultiple(t, number, divisor)
		}

		for _, number := range multipleIntegers {
			requireExactMultiple(t, number, divisor)
		}
	}
}

func TestDecimal_IsMultipleOf(t *testing.T) {
	t.Parallel()

	for _, test := range []struct {
		number, divisor decimal
		isMultiple      bool
	}{
		{decimal{3, -1}, decimal{1, -1}, true},
		{decimal{35, -2}, decimal{1, -1}, false},
		{decimal{1, 18}, decimal{7, 0}, false},
		{decimal{9, 18}, decimal{3, 0}, true},
		{decimal{10, 18}, decimal{1, 0}, true},
		{decimal{1, 300}, decimal{1, -1}, true},
		{decimal{1, 300}, decimal{3, -1}, false},
		{decimal{1, 300}, decimal{math.MaxInt64, -18}, false},
		{decimal{5, -324}, decimal{1, 0}, false},
		{decimal{0, -324}, decimal{1, 0}, true},
		{decimal{700, -2}, decimal{7, 0}, true},
		{decimal{math.MinInt64, 0}, decimal{1, 0}, true},
		{decimal{math.MinInt64, 0}, decimal{3, 0}, false},
	} {
		if isMultiple := test.number.isMultipleOf(test.divisor); isMultiple != test.isMultiple {
			t.Errorf("%v of %v: got %t, want %t", test.number, test.divisor, isMultiple, test.isMultiple)
		}
	}
}

func TestShortestDecimal_RefusesWhatIsNotFinite(t *testing.T) {
	t.Parallel()

	for _, number := range []float64{math.NaN(), math.Inf(1), math.Inf(-1)} {
		if got, isFinite := shortestDecimal(number); isFinite {
			t.Errorf("%v is read as %v", number, got)
		}
	}
}

func FuzzMultipleOf(f *testing.F) {
	for position := range multipleDoubles {
		f.Add(multipleDoubles[position], int64(position), uint8(position))
	}

	f.Fuzz(func(t *testing.T, double float64, integer int64, divisor uint8) {
		requireExactMultiple(t, double, multipleDivisors[int(divisor)%len(multipleDivisors)])
		requireExactMultiple(t, integer, multipleDivisors[int(divisor)%len(multipleDivisors)])
	})
}

func BenchmarkMultipleOf(b *testing.B) {
	check := MultipleOf[float64]("0.1")

	for name, number := range map[string]float64{"zero": 0, "fraction": 1.5, "large": 1e300, "past an int64": 1e20, "smallest": 5e-324} {
		b.Run(name, func(b *testing.B) {
			for b.Loop() {
				check.holds(number)
			}
		})
	}
}
