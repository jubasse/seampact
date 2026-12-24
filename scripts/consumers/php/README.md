Shared by the PHP consumer apps (Laravel and Symfony): `bundle.sh` bundles the reference contract with the compiler binary, `php-app.ts` serves an assembled app for the suite, and `suite/` is the composer package of the suite doubles both apps require.
`use-binary.php` points an assembled app's launcher at the binary `SEAMPACT_BIN` names and installs the runtime at its version.
