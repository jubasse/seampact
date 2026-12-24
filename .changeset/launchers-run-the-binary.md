---
---

The Gradle and Maven plugins now run the seampact binary, pinned by its SHA-256, so a Spring Boot build generates and checks exactly what the command line does, and `check` fails on a changed or stale generated file under the build directory.

The compiler binaries are published to Maven Central as gzip files (type `exe.gz`), which the plugins unpack.

PHP projects run the binary through the new `seampact/compiler` package, with `vendor/bin/seampact` and the `seampact:generate` commands of Laravel and Symfony.

Python projects run it through the `seampact-compiler` wheels, with the `seampact` command and `manage.py seampact_generate`.
