module github.com/jubasse/seampact/go/echotest

go 1.27

require (
	github.com/jubasse/seampact/go/seampact v0.1.0
	github.com/jubasse/seampact/go/seampactecho v0.1.0
	github.com/labstack/echo/v5 v5.5.0
)

replace (
	github.com/jubasse/seampact/go/seampact => ../seampact
	github.com/jubasse/seampact/go/seampactecho => ../seampactecho
)
