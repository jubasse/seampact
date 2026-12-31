package seampact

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

// appNames are the names an app writes, which keep their shape inside a major version.
var appNames = []string{
	"ClaimID", "ContractError", "Credentials", "Decision", "ErrorDetail", "Failure", "FieldDirection", "IdempotencyBegin",
	"IdempotencyClaim", "IdempotencyState", "IdempotencyStore", "Optional", "Purpose", "ResolvedScope", "ScopeValue",
	"StoredResponse", "ThrottleBucket", "Violation",
}

// TestPublicAPI_SaysWhoItIsFor reads the names as go doc shows them: a constructor or a constant of a type stands under
// that type, and its comment covers them.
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

	for _, name := range appNames {
		if _, isExported := comments[name]; !isExported {
			t.Errorf("%s is for apps, and the package does not export it", name)
		}
	}

	for name, comment := range comments {
		words := strings.Join(strings.Fields(comment), " ")
		isLabelled := strings.Contains(words, "For generated code") || strings.Contains(words, "For adapters")

		if isForApps := slices.Contains(appNames, name); isLabelled == isForApps {
			t.Errorf(`%s: for apps is %t, so its comment has to say "For generated code" or "For adapters", or it has to leave both out: %s`,
				name, isForApps, words)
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

	documented, err := doc.NewFromFiles(positions, files, "seampact")
	if err != nil {
		t.Fatal(err)
	}

	return documented
}
