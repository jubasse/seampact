package familytest_test

import (
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/forms"
)

func TestForms_LiteralsKeepTheirText(t *testing.T) {
	tasks := forms.Tasks()
	if len(tasks) != 1 {
		t.Fatalf("got %d tasks, want 1", len(tasks))
	}

	want := []string{
		"a \"quoted\" \\ `text`",
		"\x00\t\r\n\uFEFF\u202E\U000E0001\u00E9\U0001F600",
	}

	if len(tasks[0].Labels) != len(want) {
		t.Fatalf("got %d labels, want %d", len(tasks[0].Labels), len(want))
	}

	for index, label := range tasks[0].Labels {
		if label != want[index] {
			t.Errorf("label %d: got %q, want %q", index, label, want[index])
		}
	}
}

func TestForms_DescribesEachVariant(t *testing.T) {
	for want, variant := range map[string]forms.Variant{
		"empty": forms.Empty{},
		"a":     forms.Lones[0],
	} {
		got, err := forms.Describe(t.Context(), variant)
		if err != nil || got != want {
			t.Errorf("got %q and %v, want %q", got, err, want)
		}
	}

	if _, err := forms.Describe(t.Context(), nil); err == nil {
		t.Error("an unknown variant is described")
	}
}
