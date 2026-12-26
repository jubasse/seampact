package seampact

import (
	"encoding/json/v2"
	"os"
	"strings"
	"testing"
)

func TestCheckVersion_SharedVectors(t *testing.T) {
	content, err := os.ReadFile("../../fixtures/vectors/runtime-versions.json")
	if err != nil {
		t.Fatal(err)
	}

	var file struct {
		Vectors []struct {
			Installed string `json:"installed"`
			Generator string `json:"generator"`
			Serves    bool   `json:"serves"`
		} `json:"vectors"`
	}
	if err := json.Unmarshal(content, &file); err != nil {
		t.Fatal(err)
	}

	if len(file.Vectors) == 0 {
		t.Fatal("no vector read")
	}

	for _, vector := range file.Vectors {
		err := CheckVersion("example.com/runtime", vector.Installed, "tasks", vector.Generator)
		if serves := err == nil; serves != vector.Serves {
			t.Errorf("%q serves the code of %q: got %t, want %t", vector.Installed, vector.Generator, serves, vector.Serves)
		}
	}
}

func TestCheckVersion_NamesTheFix(t *testing.T) {
	err := CheckVersion("example.com/runtime", "2.0.1", "tasks", "2.1.0")
	if err == nil {
		t.Fatal("got no error")
	}

	for _, part := range []string{
		GeneratedForOtherVersion, `"tasks"`, "with the generator at 2.0.1", "`go get example.com/runtime@v2.1.0`",
	} {
		if !strings.Contains(err.Error(), part) {
			t.Errorf("%q does not say %q", err, part)
		}
	}
}
