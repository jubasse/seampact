# seampact/compiler

The `seampact` command for PHP projects: it gets the seampact binary pinned by its SHA-256, checks it and runs it.

```sh
composer require --dev seampact/compiler
vendor/bin/seampact generate
```

Every argument goes to the binary unchanged; `vendor/bin/seampact help` lists the commands. To run your own build, set `extra.seampact.binary` in your root `composer.json` to `{"path": "<file>", "sha256": "<its SHA-256>"}`.

Guide: https://jubasse.github.io/seampact/concepts/packages/

Part of [seampact](https://github.com/jubasse/seampact). Documentation: https://jubasse.github.io/seampact/
