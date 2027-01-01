---
---

The Laravel target writes a map schema as a plain array, so `@seampact/pack-laravel` answers a schema-invalid input with Laravel's 422 body, its `errors` grouped by field.

The Laravel server now reads the maps of a request and checks each of their values, and no longer skips the values below a member whose name ends in a backslash.
