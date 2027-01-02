module github.com/jubasse/seampact/go/seampactecho

go 1.27

require (
	github.com/jubasse/seampact/go/seampact v0.1.0-rc.1
	github.com/labstack/echo/v5 v5.4.7
)

require golang.org/x/time v0.15.0 // indirect

replace github.com/jubasse/seampact/go/seampact => ../seampact
