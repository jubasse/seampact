# @seampact/pack-laravel

Seampact convention pack for Laravel API Resources and paginators: data wrapping, length-aware and cursor pages.

```sh
npm install --save-dev @seampact/pack-laravel
```

Guide: https://jubasse.github.io/seampact/features/convention-packs/

Declares the `laravel` format (`data` wrapping for items, tables and lists, `{ data, meta }` for pages) and the `laravelPages` and `laravelCursor` paging styles.

- Sets `conventions.format: laravel` and `conventions.paging.default: laravelPages`; a later layer may choose others.
- Errors answer Laravel's own body, `{ message, code }` (`detail` and the code's params beside them), and a schema-invalid input answers `422 { message, code, errors: { <field>: [<message>] } }` like a `ValidationException`, under the code `api.validation_failed`. Refuses, until a consumer needs it, the paginator's `meta.links`.
