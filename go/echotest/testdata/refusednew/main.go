// Command refusednew prints why New of the api of calls refuses an app that gives hooks, no handlers and no store.
package main

import (
	"fmt"

	"github.com/jubasse/seampact/go/echotest/generated/calls"
)

type hooks struct{ calls.Hooks }

func main() {
	_, err := calls.New(nil, hooks{}, calls.Options{})
	fmt.Println(err)
}
