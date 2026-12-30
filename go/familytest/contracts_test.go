package familytest_test

import (
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/calls"
)

func TestEveryOperationHasItsRouteAndItsErrorFormat(t *testing.T) {
	for _, operation := range calls.Operations() {
		if operation.Method == "" || operation.Request.Template == "" || operation.ErrorFormat == nil {
			t.Errorf("operation %q is not whole", operation.ID)
		}
	}
}
