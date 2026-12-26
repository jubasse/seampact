package seampact

import (
	"runtime"
	"slices"
	"sync"
	"testing"
	"time"
)

type testEngine struct{ routes []string }

func (e *Engines[Engine]) count() int {
	e.mutex.RLock()
	defer e.mutex.RUnlock()

	return len(e.checked)
}

func TestEngines_ListsTheApisOfOneEngine(t *testing.T) {
	t.Parallel()

	var engines Engines[testEngine]

	first, second := &testEngine{routes: []string{"a"}}, &testEngine{routes: []string{"b"}}
	tasks, admin := apiOn("tasks", nil), apiOn("admin", nil)

	engines.Add(first, tasks)
	before := engines.On(first)

	engines.Add(first, admin)
	engines.Add(first, tasks)
	engines.Add(second, admin)

	if got := engines.On(first).apis; !slices.Equal(got, []*API{tasks, admin}) {
		t.Errorf("the first engine has %d apis, want tasks and admin", len(got))
	}

	if got := engines.On(second).apis; !slices.Equal(got, []*API{admin}) {
		t.Errorf("the second engine has %d apis, want admin", len(got))
	}

	if len(before.apis) != 1 {
		t.Error("an Add changed what On had given")
	}

	if got := engines.On(&testEngine{}).apis; len(got) != 0 {
		t.Errorf("an unknown engine has %d apis", len(got))
	}

	runtime.KeepAlive(first)
	runtime.KeepAlive(second)
}

func TestEngines_ForgetsADroppedEngine(t *testing.T) {
	t.Parallel()

	var engines Engines[testEngine]

	kept := &testEngine{routes: []string{"kept"}}
	engines.Add(kept, apiOn("tasks", nil))

	for range 100 {
		engines.Add(&testEngine{routes: []string{"dropped"}}, apiOn("tasks", nil))
	}

	deadline := time.Now().Add(10 * time.Second)

	for engines.count() > 1 && time.Now().Before(deadline) {
		runtime.GC()
		time.Sleep(time.Millisecond)
	}

	if count := engines.count(); count != 1 {
		t.Errorf("%d engines are known, want the kept one", count)
	}

	if len(engines.On(kept).apis) != 1 {
		t.Error("the kept engine lost its api")
	}
}

func TestEngines_ServesManyGoroutines(t *testing.T) {
	t.Parallel()

	const goroutines = 32

	var (
		engines Engines[testEngine]
		group   sync.WaitGroup
	)

	shared := &testEngine{routes: []string{"shared"}}

	for range goroutines {
		group.Go(func() {
			engines.Add(shared, apiOn("tasks", []string{"/v1"}, "GET /v1/tasks"))

			if len(engines.On(shared).MethodsAt("/v1/tasks")) != 2 {
				t.Error("an api just added is not found")
			}
		})
	}

	group.Wait()

	if got := len(engines.On(shared).apis); got != goroutines {
		t.Errorf("%d apis are known, want %d", got, goroutines)
	}
}
