// Package seampact is the framework-free runtime of the seampact Go server targets.
//
// The code `seampact generate` writes into an app calls it, through the adapter module of the app's framework. An app
// itself uses the types its handlers, hooks, rules and idempotency store exchange with the boundary. What only
// generated code and adapters use says so, and follows the generator's version.
package seampact
