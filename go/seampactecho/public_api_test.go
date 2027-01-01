package seampactecho

import (
	"go/ast"
	"go/doc"
	"go/parser"
	"go/token"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

// TestPublicAPI_SaysWhoItIsFor reads the names as go doc shows them: a constructor or a constant of a type stands under
// that type, and its comment covers them. An app writes none of the names of an adapter.
func TestPublicAPI_SaysWhoItIsFor(t *testing.T) {
	comments := map[string]string{}

	documented := documentation(t)
	for _, each := range documented.Types {
		comments[each.Name] = each.Doc
	}

	for _, each := range documented.Funcs {
		comments[each.Name] = each.Doc
	}

	for _, each := range slices.Concat(documented.Consts, documented.Vars) {
		comments[strings.Join(each.Names, ", ")] = each.Doc
	}

	for name, comment := range comments {
		words := strings.Join(strings.Fields(comment), " ")

		if !strings.Contains(words, "For generated code") && !strings.Contains(words, "For adapters") {
			t.Errorf(`%s: its comment has to say "For generated code" or "For adapters": %s`, name, words)
		}
	}
}

func documentation(t *testing.T) *doc.Package {
	t.Helper()

	names, err := filepath.Glob("*.go")
	if err != nil {
		t.Fatal(err)
	}

	var files []*ast.File

	positions := token.NewFileSet()

	for _, name := range names {
		if strings.HasSuffix(name, "_test.go") {
			continue
		}

		file, err := parser.ParseFile(positions, name, nil, parser.ParseComments)
		if err != nil {
			t.Fatal(err)
		}

		files = append(files, file)
	}

	documented, err := doc.NewFromFiles(positions, files, "seampactecho")
	if err != nil {
		t.Fatal(err)
	}

	return documented
}
