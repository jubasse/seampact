package seampact

import (
	"runtime"
	"slices"
	"sync"
	"weak"
)

// Engines lists the apis checked on each engine of a framework, and keeps no engine alive. Its zero value is ready.
// For adapters.
type Engines[Engine any] struct {
	mutex   sync.RWMutex
	checked map[weak.Pointer[Engine]][]*API
}

// Add records an api on the engine its Check has passed on, once.
func (e *Engines[Engine]) Add(engine *Engine, api *API) {
	key := weak.Make(engine)

	e.mutex.Lock()
	defer e.mutex.Unlock()

	apis, isKnown := e.checked[key]
	if slices.Contains(apis, api) {
		return
	}

	if !isKnown {
		runtime.AddCleanup(engine, e.forget, key)
	}

	if e.checked == nil {
		e.checked = map[weak.Pointer[Engine]][]*API{}
	}

	e.checked[key] = append(apis, api)
}

// On gives the apis checked on an engine so far.
func (e *Engines[Engine]) On(engine *Engine) Mounted {
	e.mutex.RLock()
	defer e.mutex.RUnlock()

	return Mounted{apis: e.checked[weak.Make(engine)]}
}

func (e *Engines[Engine]) forget(key weak.Pointer[Engine]) {
	e.mutex.Lock()
	defer e.mutex.Unlock()

	delete(e.checked, key)
}
