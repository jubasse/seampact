// Command missinghook must not build: its hooks have no AuthenticateUser, the hook of the api of taskspaging.
package main

import "github.com/jubasse/seampact/go/echotest/generated/reference/taskspaging"

type hooks struct{}

func main() {
	_, _ = taskspaging.New(nil, hooks{}, taskspaging.Options{})
}
