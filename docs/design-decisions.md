# Design decisions

The ADRs cite product decisions by id (`A<n>`); [`decisions.md`](decisions.md) states each one.

| ADR | Decision |
|---|---|
| [0001](adr/0001-toolchain.md) | toolchain |
| [0002](adr/0002-grammar.md) | YAML grammar |
| [0003](adr/0003-schema-language.md) | schema language (sections in [adr/0003-schema-language/](adr/0003-schema-language/)) |
| [0004](adr/0004-ir-shape.md) | IR shape |
| [0005](adr/0005-ir-evolution.md) | IR evolution |
| [0006](adr/0006-compiler-pass-pipeline.md) | compiler passes |
| [0007](adr/0007-cross-language-naming.md) | cross-language naming |
| [0008](adr/0008-convention-packs-and-extensions.md) | convention packs and user extensions |
| [0009](adr/0009-modular-packaging-and-target-composition.md) | packages and how generators compose |
| [0010](adr/0010-native-generators.md) | Java and PHP generators and the standalone compiler (sections in [adr/0010-native-generators/](adr/0010-native-generators/)) |
| [0011](adr/0011-distribution.md) | bundles, the app config and installs |
| [0012](adr/0012-access-hooks.md) | authenticate, decide and resolve-scope hooks (sections in [adr/0012-access-hooks/](adr/0012-access-hooks/)) |
| [0013](adr/0013-signed-webhooks.md) | inbound signed webhooks |
| [0014](adr/0014-room-for-real-time-and-rpc.md) | room for real-time and RPC |
| [0015](adr/0015-codegen-determinism-and-conformance.md) | deterministic generation and the conformance suite |
| [0016](adr/0016-nestjs-target.md) | the NestJS server target (sections in [adr/0016-nestjs-target/](adr/0016-nestjs-target/)) |
| [0017](adr/0017-fastify-target.md) | the Fastify server target |
| [0018](adr/0018-express-target.md) | the Express server target |
| [0019](adr/0019-adonis-target.md) | the AdonisJS server target |
| [0020](adr/0020-hono-target.md) | the Hono server target and the Web-standard adapter |
| [0021](adr/0021-front-query-targets.md) | the front query targets and the React target (sections in [adr/0021-front-query-targets/](adr/0021-front-query-targets/)) |
| [0022](adr/0022-spring-boot-target.md) | the Spring Boot server target (sections in [adr/0022-spring-boot-target/](adr/0022-spring-boot-target/)) |
| [0023](adr/0023-laravel-target.md) | the Laravel server target (sections in [adr/0023-laravel-target/](adr/0023-laravel-target/)) |
| [0024](adr/0024-symfony-target.md) | the Symfony server target (sections in [adr/0024-symfony-target/](adr/0024-symfony-target/)) |
| [0025](adr/0025-runtime-packaging.md) | runtime packaging and version guards |
| [0026](adr/0026-python-fastapi-target.md) | the Python core and the FastAPI server target (sections in [adr/0026-python-fastapi-target/](adr/0026-python-fastapi-target/)) |
| [0027](adr/0027-django-targets.md) | the Django layer, the Django REST Framework and the Django Ninja server targets (sections in [adr/0027-django-targets/](adr/0027-django-targets/)) |
| [0028](adr/0028-app-input-rules.md) | app input rules: the app's own rules, in its validator library, run at step 8b before the handler |
| [0029](adr/0029-api-platform-target.md) | the API Platform server target |
| [0030](adr/0030-nextjs-target.md) | the Next.js server target |
| [0031](adr/0031-rust-core.md) | the 2.0.0 Rust core: one binary with the generators, short target ids, launchers, packages per registry, bytes that change once |
| [0032](adr/0032-go-targets.md) | the echo and gin server targets: a framework-free runtime core, generated checks, published Go modules |
| [0033](adr/0033-rust-targets.md) | the axum and actix-web server targets for Rust apps |
