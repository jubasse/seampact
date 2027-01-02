package echotest_test

import (
	"net/http"
	"testing"
)

func TestACreatedTaskIsA201AndItsRetryTheSameReplyWithOneHandlerCall(t *testing.T) {
	probe := &app{}
	server := probe.serve(t)

	first := post(t, server, createTaskPath, createHeaders(), createTaskBody)
	retry := post(t, server, createTaskPath, createHeaders(), createTaskBody)

	if first.status != http.StatusCreated {
		t.Fatalf("first: %d %s", first.status, first.body)
	}

	if retry.status != first.status || retry.body != first.body {
		t.Errorf("retry: %d %s, first: %d %s", retry.status, retry.body, first.status, first.body)
	}

	if retried, sent := retry.header.Get("Location"), first.header.Get("Location"); retried != sent || sent == "" {
		t.Errorf("Location of the retry %q, of the first %q", retried, sent)
	}

	if handlerCalls := probe.createCalls.Load(); handlerCalls != 1 {
		t.Errorf("%d handler calls", handlerCalls)
	}
}
