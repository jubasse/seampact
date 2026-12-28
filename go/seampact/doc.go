// Package seampact is the framework-free runtime of the seampact Go server targets.
//
// The code `seampact generate` writes into an app calls it, through the adapter module of the app's framework. An app
// itself uses the types its handlers, hooks, rules and idempotency store exchange with the boundary: these keep their
// shape inside a major version.
//
// A name whose comment says "For generated code" or "For adapters" is not for apps. It may change in a minor version,
// with the generated code and the adapter modules: regenerate with the generator at the version of this module.
package seampact
