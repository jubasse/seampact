package echotest_test

import (
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/seampact"
)

const otherVersion = "9.9.9"

// goCommand runs the go tool in this module and gives what it wrote.
func goCommand(t *testing.T, arguments ...string) (string, error) {
	t.Helper()

	written, err := exec.CommandContext(t.Context(), "go", arguments...).CombinedOutput() //nolint:gosec // The tests name every argument.

	return string(written), err
}

// overlayOfAnotherRuntime is the go overlay that puts the module seampact at another version than the packages.
func overlayOfAnotherRuntime(t *testing.T) string {
	t.Helper()

	versionFile, err := filepath.Abs("../seampact/version.go")
	if err != nil {
		t.Fatal(err)
	}

	source, err := os.ReadFile(versionFile) //nolint:gosec // A file of this repository.
	if err != nil {
		t.Fatal(err)
	}

	declared := "const Version = " + strconv.Quote(seampact.Version)
	if !strings.Contains(string(source), declared) {
		t.Fatalf("%s does not declare %s", versionFile, declared)
	}

	directory := t.TempDir()
	replacement := filepath.Join(directory, "version.go")
	upgraded := strings.Replace(string(source), declared, "const Version = "+strconv.Quote(otherVersion), 1)

	if err := os.WriteFile(replacement, []byte(upgraded), 0o600); err != nil { //nolint:gosec // Inside the directory of the test.
		t.Fatal(err)
	}

	overlay, err := json.Marshal(map[string]map[string]string{"Replace": {versionFile: replacement}})
	if err != nil {
		t.Fatal(err)
	}

	overlayFile := filepath.Join(directory, "overlay.json")
	if err := os.WriteFile(overlayFile, overlay, 0o600); err != nil {
		t.Fatal(err)
	}

	return overlayFile
}

func TestNewRefusesNilHandlersANilStoreAndAnotherVersionInOneErrorTheVersionFirst(t *testing.T) {
	written, err := goCommand(t, "run", "-overlay="+overlayOfAnotherRuntime(t), "./testdata/refusednew")
	if err != nil {
		t.Fatalf("%v: %s", err, written)
	}

	problems := strings.Split(strings.TrimSpace(written), "\n")
	named := []string{"runtime.generated-for-other-version", "implements Handlers", "Options.IdempotencyStore"}

	if len(problems) != len(named) {
		t.Fatalf("%d problems instead of %d: %s", len(problems), len(named), written)
	}

	for position, name := range named {
		if !strings.Contains(problems[position], name) {
			t.Errorf("the problem %d does not name %q: %s", position, name, problems[position])
		}
	}

	if !strings.Contains(problems[0], otherVersion) {
		t.Errorf("the installed version is not named: %s", problems[0])
	}
}

func TestAPackageWithoutAHookMethodDoesNotBuildAndTheErrorNamesIt(t *testing.T) {
	written, err := goCommand(t, "build", "-o", os.DevNull, "./testdata/missinghook")
	if err == nil {
		t.Fatal("the package builds")
	}

	const refusal = "does not implement taskspaging.Hooks (missing method AuthenticateUser)"
	if !strings.Contains(written, refusal) {
		t.Errorf("the build does not fail on %q: %s", refusal, written)
	}
}
