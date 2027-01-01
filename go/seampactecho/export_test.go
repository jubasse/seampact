package seampactecho

// MarkChecked lets a test serve a boundary as after its Check.
func MarkChecked(b *Boundary) { b.checked.Store(true) }
