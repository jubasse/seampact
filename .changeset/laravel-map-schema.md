---
---

The Laravel target writes a map schema as a plain array, so `@seampact/pack-laravel` answers a schema-invalid input with Laravel's 422 body, its `errors` grouped by field.
