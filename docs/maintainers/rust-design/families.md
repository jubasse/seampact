# Rust design: the generator families and the shared planning

> The TypeScript writer of the expected outputs (`scripts/oracle/cli.ts`, its recorders) and `differences.yaml` named below are gone: the oracle compares exactly and `cargo xtask oracle --bless` writes the expected files ([oracle README](../../../crates/oracle/README.md)).

Layer 3.4 of the 2.0.0 port ([rust-rewrite.md](../rust-rewrite.md), "Order"): every first-party generator, the shared planning crate `seampact-plan`, and how families share code so that a new framework or language does not mean a new generator. It implements the contract of the [generators](generators.md) note, sections 2 and 3, and reuses the brief and coverage conventions of the [passes](passes.md) note, sections 6 and 7. A lane uses these shapes as given; a gap goes to the lead. Evidence for the choices that depend on Rust or crate behaviour is in "Spike evidence". Line counts are TypeScript function lines from the tables of `families/` unless a row says otherwise.

## 1. Scope

Two phases, in this order; each family follows the one it links to or imports.

| Phase | Family | Library crate | Target crates (modules of the library in brackets) | Function lines |
|---|---|---|---|---|
| TypeScript | ts (the reference) | `family-typescript` (81) | `gen-ts` (949) | 1,030 |
| | validators | `family-validators` (179), its plan part in `seampact-plan` (821) | `gen-zod` (226), `gen-yup` (321), `gen-class-validator` (556) | 2,103 |
| | node-server | `family-node-server` (2,582 with its two modules), its plan part in `seampact-plan` (755) | `gen-fastify` (256), `gen-nestjs` (358), `gen-nextjs` (89), `gen-adonis` (225), `gen-msw` (556), [hono], [express] | 4,821 |
| | fetch-client | `family-fetch-client` (30 with its module), its plan part in `seampact-plan` (820) | `gen-fetch` (297), [axios] | 1,147 |
| | front-queries | `family-front-queries` (728), its plan part in `seampact-plan` (299) | `gen-react` (922), `gen-vue` (561), `gen-angular` (587) | 3,097 |
| Code model | the code model | `code-model` | none | new code |
| | php | `family-php` (3,560 non-blank) | `gen-laravel` (1,235), `gen-symfony` (1,685), `gen-api-platform` (419) | 6,899 non-blank |
| | python | `family-python` (2,537), `family-django` (456) | `gen-fastapi` (518), `gen-drf` (1,285), `gen-ninja` (355) | 5,151 non-blank |
| | jvm | none | `gen-spring-boot` (2,843 non-blank, Kotlin writing Java) | 2,843 non-blank |

- The TypeScript phase totals 12,232 function lines, the 34 of the four `seampact-plan` helpers included; a plan part is counted in its family's row. The code-model phase totals 14,893 non-blank lines of PHP, Python and Kotlin (`families/native.tsv`). Runtime packages are excluded (they stay in their language, like every runtime), and so are the native CLI entry points (layer 3.5).
- **Order.** `ts` provides the `types` link every server and client case reads, `validators` the link every server reads, and `node-server` imports `validators` (9 imports). `fetch-client` provides the `client` link the fronts read. The code-model phase starts after the last TypeScript family. Inside it, PHP comes first: `family-php` holds the most complete copy of the shared planning (`KeptForms.php` 1,042 lines against 528 in Python and 397 in Kotlin).
- **First family.** `codegen-ts` is the reference. A later family copies its shape, not the probe's: the probe holds its metadata inline and switches instances (`UnsupportedKindSwitch`, `PROBES: [&dyn Generator; 3]`). Those are oracle devices, not patterns.
- **Waits, each refused by name.**

| Left out | Where it lands | Until then |
|---|---|---|
| A short id whose family is not built | its family's last brief | `config.target.not-built` (generators.md section 3) |
| The blank-line and width rules of ADR 0031 "Bytes that change once" | once per family after parity, one PR per language | Prettier's default settings for TypeScript (`seampact-format` sets `printWidth` 80 over oxc's defaults, which match Prettier 3's otherwise); the 1.x layout for the code-model languages |
| `exec`, and whether its protocol carries a plan | 2.0.0 feature after parity | `config.target.exec-not-available`; an `exec` generator does its own planning until then |
| The `format` config key | 2.0.0 feature after parity | as generators.md section 1 |
| The runtimes (`@seampact/server-runtime`, the front runtime, the PHP, Python and Spring runtimes) | not ported: generated code imports them | unchanged packages |
| The template packs (`packages/packs/*`) | not generators: the compiler reads them (layer 3.1) | unchanged |
| The native CLIs' own commands (Gradle and Maven plugins, Composer and Python entry points) | layer 3.5, the launchers | unchanged |

## 2. `seampact-plan`

**What it plans.** The language-neutral half of every family. A family calls it from its own `generate`, with its parsed options and its links, at the point where its TypeScript calls the library function. The request has no plan member: the plan reads per-family options (`infinite`, `rules`) and the linked descriptors (`planQueries(ir, client, { infinite })`, `query-plan.ts:79-83`), which exist only after `parse_options` and the link check.

- **Kept and refused forms**: the forms every family of a kind refuses, from the IR and the capability data the family passes.
- **Routes.** Route order, path segments, and the segments a router cannot read. Each router's syntax is data: a `RouterSyntax` const in the framework row (parameter form, what it refuses), passed to the plan function. This replaces `node-server/route-order.ts` and `path-segment-refusals.ts`, and the routes half of `RouteHelpers.php` and `route_helpers.py`.
- **Headers.** Identity, fingerprint, response and client-filled headers (`node-server/identity-headers`, `fingerprint-headers`, `response-headers`).
- **Paging.** The paging entry (`node-server/paging-entry`), the next-page rule; a client's page facts are in the client plan below.
- **Success bodies.** The format envelope around a handler's payload and where the payload sits (`node-server/success-envelope`), and the IR templates as the boundary runtime renders them. Those come from `template` in `node-server/route-table-source`, whose file also prints (`sourceOf`) and so stays in `family-node-server`'s table; the plan holds `template` because the paging entry and the envelope push its refusals in their walk. `node-server/response-shape` stays in the library: its served shapes are the node-server runtime's.
- **Validation rules.** `validators/type-plan`, `schema-plan`, `operation-input-plan`, `validators-plan`, `integer-step` and `wire-name-check`: what every validator library checks, whatever its syntax. `rules-option` is the validators options parser (`parseValidatorsOptions`, codes `options.*`): it stays in `family-validators`. So does `layout`, whose `planValidatorsLayout` names the TypeScript exports: the family plans the layout first and passes it to `plan_validators`, which keeps it in the plan; the `ValidatorsLayout` type is the plan's.
- **Client plan.** `fetch-client/operation-plan`, `success-reader` and `wire-format`, in `seampact_plan::client`: each operation's request and success plan (method, query wire forms, header keys, JSON body, idempotency, budget and deadline, each success's payload path or page facts, the recognised errors), and the wire-format forms a client refuses. The MSW target reads the same plan for its mock answers. `type-namespace` names a TypeScript import and stays in `family-fetch-client`; the client targets' `errorStyle` option is the client descriptor's `ClientErrorStyle` of `seampact-target`.
- **Queries.** `front-queries/query-plan` and the next-page rule it reads (`next-page-rule`), in `seampact_plan::queries`, with the client descriptor and the `infinite` option as arguments; its warnings (`paging.infinite.skipped`) are returned as the TypeScript returns them. The front options parser `query-options` stays in `family-front-queries`; the switch values it reads are typed in `target_options`.
- **Shared target options.** Typed values with `Deserialize` (`ResponsesMode`, `FrameworkEtagMode`, `CompressionOption`, ...), in `seampact_plan::target_options`; the parser `node-server/options` stays in `family-node-server`. Each family's `Options` names the fields it takes, typed with them. Options are shared field by field, never through `#[serde(flatten)]`: flatten loses the pointer and turns an unknown key into `options.invalid` (spike).
- **The four language-neutral `codegen-core` helpers**: `client-filled-headers`, `query-list-wire`, `not-generated-forms`, and `mounted-base-paths`, which moves out of `crates/generate/src/mounted_base_paths.rs` (a family cannot reach `seampact-generate`).

**Where each file goes.** The split above is read from the file headers. Each library's plan seam (section 8) confirms it against the bodies and moves those files to `plan` in `FAMILY_CRATES`. A file that prints TypeScript stays in its library: `route-table`, `boundary-files`, `server-types`, the query and fetch modules, `layout`, `module-source`, `rules-option`, and so on.

**Shape.** Types and functions live together in `seampact-plan`, which depends on `seampact-target` (for `Refusal`, `IrLocation`, `GenerateWarning`); `seampact-target` does not know it, so nothing cycles. The plan structs are plain public data built in `seampact-plan`, not `#[non_exhaustive]`: a `#[non_exhaustive]` struct cannot be written by a struct expression in another crate (`E0639`), and every family writes a `static RouterSyntax`.

**Refusal merge rule: the TypeScript walk order.** Each plan function keeps the TypeScript's way of returning refusals, and the family calls it where the TypeScript does:

- A function the TypeScript hands the caller's `refusals: Refusal[]` takes `refusals: &mut Vec<Refusal>` and pushes in the same places.
- A function that returns `Refused`, or a plan with its collected refusals, returns `Result<Plan, Refused>` or `Collected { plan, refusals }`. `planValidatorsCollectingRefusals` (`validators-plan.ts:18-20`) is the variant for a target that adds refusals of its own.
- A family then merges as its TypeScript does. `codegen-class-validator` takes the plan's refusals first, then `refuseDtoForms`, then `without_repeats` (`generate.ts:50-55`). Hono pushes `literalSegmentRefusals` and `mixedSegmentRefusals` before `handlerMapDeclarations` pushes the library's (`hono-module.ts`).
- No `Kept` or `Refused` wrapper per item and no reordering. The oracle's refusal order holds because the calls are where the TypeScript's are.

**Errors.** A plan function whose TypeScript throws returns `Result<_, TargetFailure>`, with `TargetFailure::Internal` at the throw, and the family passes it on with `?`.

**Refusal codes.** `seampact_plan::refusal_code` holds the plan's literal codes (`names.collision`, `query-plan.ts:269`; `paging.infinite.skipped`, `:188`) with `ALL`, as each family crate does (section 5).

**Built.** Seam F brings the crate with the four helpers whole. Each part's types come in the plan seam of the library that first reads it (validators PV, node-server PN, fetch-client PF, front-queries PQ), in new modules of `seampact-plan` only, so a plan seam touches no crate a running lane edits. Each part's bodies come in that library's first briefs. "Built before the second family" holds: seam F lands before `validators`.

## 3. The sharing criterion

**Criterion** (code lines as measured here: Rust lines without blanks, docs or inline tests):

- A new Node server, front framework or client library is one framework-table row, plus under about 150 code lines of its own, plus its line in `FIRST_PARTY_TARGETS`, the registry and the compatibility data.
- A new PHP-, Python- or Java-like language is its rules in `code-model` (a `LanguageRules` table, naming rules, type mapping) and a small idiom table in its `family-<lang>`, plus one row of the writer's extension table. It needs no printer, no planning and no declaration building of its own: the api-declarations builder of `code-model` (section 4) decides which records, interfaces, enums and exceptions an api has.

**How TypeScript shares: family libraries, not a code model.** TypeScript output is source text built from string parts, then formatted by oxc (ADR 0031 "Formatting"). A TypeScript code model would duplicate oxc's printer. The libraries already carry the TypeScript sharing, as shown by the measured TS sizes of `packages/targets` (non-test lines):

| Kind | Library | Thin targets on it | Heavy targets on it | Verdict |
|---|---|---|---|---|
| Node server | `node-server` 4,307 | hono 70, express 73, nextjs 148 | fastify 578, nestjs 514, adonis 421 (own validator libraries and docs modules), msw 830 | the criterion holds; the heavy ones carry their own validator or docs adapter |
| Client | `fetch-client` 1,073 | axios 82 | fetch 512 | holds once axios's imports of `codegen-fetch` move into the library |
| Front | `front-queries` 1,549 | none | react 1,407, vue 948, angular 1,371 | fails today: each repeats `generate.ts` (202, 164, 161) and the shared half of its TanStack hooks module |

The fronts get two changes:

- **The front skeleton.** `generate.ts` (module list, `librarySources`, `refuseUnsupportedArtefacts`) becomes one `FrontFramework` table in `family-front-queries`: module names, the hook or composable prefix, the client directive, and the query libraries the framework offers. Brief Q1 ports the shared shape, and Q2 and Q3 port only what differs.
- **One TanStack hooks module in the library.** `codegen-react/src/tanstack/hooks-module.ts` (85) and `codegen-vue/src/tanstack/composables-module.ts` (84) share the forms flags, the TanStack import list and the queries-module name list verbatim (about 25 TS lines; 62 of about 170 non-blank lines differ). Q1 ports that shared half into `family-front-queries`; a framework gives only its hook-line function and its import module. The queries module is already a `TanstackAdapter` data row (30 and 35 lines).
- **Cost of a new framework with TanStack**: the `FrontFramework` row (about 8 code lines) plus the hook-line function and import module (about 60 TS lines, about 120 code lines at the 2 times ratio, section 7), plus its `FIRST_PARTY_TARGETS` and registry lines: **about 130 code lines, under 150**. SWR, RTK and Pinia Colada are framework-specific libraries, not part of a new framework's cost: a framework that also wants one of them pays for that library.

**Paper cost 1: a fictional Node server `koa`**, against today's crates. The row and statics are spike-measured (`FrameworkRow` literal, `static KOA_FRAMEWORK`, `static KOA`); the rest is estimated.

| Line | Where | Code lines |
|---|---|---|
| framework row (`id`, compatibility package, docs-off fix, native docs on or off) | `family-node-server/src/frameworks/koa.rs` | 6 |
| `static KOA_FRAMEWORK: NodeFramework` (metadata from `node_server_metadata(&ROW)`, module name, module source fn) | same | 9 |
| `pub static KOA: NodeServer = NodeServer { framework: &KOA_FRAMEWORK }` | same | 1 |
| the framework module source (hono's `honoModuleSource`: 30 function lines, TSV row 140, 42 non-blank, mostly literal lines) | same | 60 to 85 |
| `first_party("koa", &["@seampact/codegen-koa"])` | `crates/target/src/registry.rs` | 1 |
| `&KOA` in `registry()` | `crates/generators/src/lib.rs` | 1 |
| compatibility record | `spec/src/compatibility` data (JSON, shared with 1.x) | 0 Rust |
| **Total** | | **78 to 100**, under 150 |

The runtime placement (`@seampact/server-runtime/koa`) is runtime code, outside the count, as for hono today.

No `Cargo.toml` changes: a module of a library adds no crate. A framework with its own validator or docs adapter (fastify, nestjs, adonis) is a `gen-<id>` crate. Rule: a framework whose own TS, `target.ts` excluded (it becomes the row), is under 75 lines (150 code lines) is a module of its library; otherwise it is a crate.

**Paper cost 2: a fictional code-model language** (C#-like, for an ASP.NET target), with the api-declarations builder of `code-model`:

| Line | Where | Source-equivalent lines |
|---|---|---|
| `LanguageRules` const: indent, width, block open and close, terminator, comment and doc-comment syntax, string-literal escapes, null test, visibility keywords, attribute syntax | `code-model/src/languages/csharp.rs` | about 45 (the spike's statement rules take 5 fields; expressions about 15 more) |
| naming rules: reserved words (data), case of types, members and files (PHP's names files: about 88 non-blank) | same | about 88 |
| type mapping: each IR type use to a language type (PHP's is `PhpTypes.php` + `PhpType.php`, 126 non-blank) | same | about 126 |
| idiom table: record form, one validation attribute per rule kind, runtime class names, regex dialect (PHP's: `RuntimeClasses` 28, `SchemaMemberAttributes` 11, `DocComments` 17, `PcrePattern` 27 non-blank) | `family-csharp/src/idioms.rs` | about 83 |
| extension row (`.cs`, `// <header>`, passed through) | `crates/writer/src/finish_files.rs` | 1 |
| declaration building, printer, planning, kept forms, refusals | none: `code-model` and `seampact-plan` | 0 |
| **Total** | | **about 340 source-equivalent lines, so about 680 code lines at the 2 times ratio of section 7** (the freeze review estimated about 550 from its row counts), all rules and tables: no generator code |

- **Parity adds idiom rows.** The 1.x outputs differ in declaration shape per language: Spring writes `HandlerTypes` and `SecurityTypes` where PHP writes `HandlerAccessTypes` and `IdentityTypes`. Each such divergence becomes an idiom row or a builder option, and seam NC lists them per language from the 1.x outputs.
- **Where the criterion holds.** For the language itself. The builder covers the declaration kinds PHP, Python and Java write today (records, interfaces, enums, exceptions, their members, nullability and validation attributes). A kind no current language writes is new builder code, shared by every language that comes after.
- **Where it does not.** A language whose validation goes through a library with its own model (Pydantic: `pydantic_models` 295, `pydantic_layout` 145, `pydantic_forms` 45 non-blank) also needs that library's `family-<library>`, as a TypeScript validator library does (zod: 226 function lines). That is the cost of a validator library, not of the language.
- Then a framework on that language is a `gen-<id>` crate that prints through the builder and sizes like `gen-laravel`.

**Measured duplication that the code-model phase removes**, in non-blank lines (`families/native.tsv`):

| Concept | PHP | Python | Kotlin |
|---|---|---|---|
| planning (kept forms, response headers, route helpers, handler forms, refusals, redacted members, sort keys) | 1,446 (`KeptForms` 875) | 774 (`kept_forms` 405) | 570 (`KeptForms`, `ResponseHeaderEntries`, `HandlerForms`) |
| declaration building | about 1,880 (`OperationTypes` 218, `IdentityTypes` 195, `ApiLayout` 172, `ContractClass` 171, `HandlerAccessTypes` 126, `SchemaTypes` 97, `ContractExceptions` 57, ...) | about 990 (`operation_types` 340, `pydantic_models` 295, `pydantic_layout` 145, `contract_module` 111, `input_schemas` 100) | sized by seam NC (`OperationTypes`, `SchemaTypes`, `HandlerTypes`, `SecurityTypes`, `ContractTableType`) |
| printer, names, type mapping | 84 + 27 + 126 | `printer` 132, `names` 107, `source_lines` 24 | `JavaLayout`, `JavaTypes` |

- **Planning.** 2,790 of the 14,893 lines (18.7 percent). The PHP share is ported, into `seampact-plan`, and the Python and Kotlin twins get `skip:` trace lines that point to it. A rule that matches a TypeScript plan function is ported once from the TypeScript.
- **Declaration building.** The PHP builder becomes the `code-model` api-declarations builder. The Python and Kotlin twins keep only their idioms; seam NC sizes that split from `native.tsv`.
- **Printers.** They become `code-model` and its three `LanguageRules`.

**Metadata fits the budget** through const constructors in `seampact-target` and a `const fn` per library:

- `ArtefactDeclaration::on(id)`, `ArtefactDeclaration::off(id)`, `.needing(&[ids], MissingNeed)`, `LinkNeed::listed(&[styles])`, `LinkNeed::from_compatibility()`, `.optional(own_library)`.
- Each library has a `const fn <library>_metadata(row: &FrameworkRow) -> TargetMetadata`.
- The probe's 46 lines of metadata become 6 lines per row.
- An artefact list built in a `const fn` must be a named `const` slice that the function selects. A slice literal of `const fn` calls is a temporary, not a `'static` (spike, `E0716`).

## 4. Crates

| Crate | Directory | Holds | Depends on (beyond `target`, `ir`, `json`, `js`, `naming`) |
|---|---|---|---|
| `seampact-plan` | `crates/plan` | the plan parts of section 2, types and functions; its `refusal_code`; the four helpers; `mounted_base_paths` (moved) | none |
| `seampact-family-typescript` | `crates/family-typescript` | the TypeScript printing basics shared by at least two libraries: `planned-names` (`type_script_identifier`, `require_name`, `declared_type_identifier`), `api-index`, `property-key`, `module_specifier_literal` (section 5) | none |
| `seampact-family-<library>` | `crates/family-validators`, `family-node-server`, `family-fetch-client`, `family-front-queries` | the library's printing, its framework table, its adapter type (`NodeServer`, `FrontQueries`, ...), the modules of its thin frameworks, its `refusal_code` module | `plan`, `family-typescript`; `family-node-server` also `family-validators` |
| `seampact-gen-<id>` | `crates/gen-<id>` | a framework with code of its own; its row and `static` | its libraries |
| `seampact-code-model` | `crates/code-model` (code-model phase) | the tree (files, declarations, statements, expressions, type uses); the api-declarations builder over the plan (which records, interfaces, enums and exceptions an api has, their members, nullability and validation attributes); `LanguageRules` for PHP, Python and Java; the printer with the ADR 0031 blank-line and width rules per language | `plan` |
| `seampact-family-php`, `-python`, `-django` | `crates/family-*` | the language's idioms only: record form, attribute and annotation table, runtime class names, over the builder | `plan`, `code-model` |

- **Direction.** `xtask/src/deps.rs` reads the `family-*` and `gen-*` directories and allows `target`, `ir`, `json`, `js`, `naming`, `plan` and any `family-*` under any generator crate (`deps.rs:121-123`). `code-model` joins that base list in the code-model seam. No family reaches `seampact-generate`, a pass crate, `cli` or `cli-config`. No `gen-*` reaches another `gen-*`: `codegen-axios` importing `codegen-fetch` becomes `family-fetch-client` holding both. `cargo tree -e normal` is the check, as now.
- **Library edges are checked, target edges are not.** Seam F adds to `deps.rs` the fixed table of library-to-library edges: `family-validators`, `family-fetch-client` and `family-front-queries` reach `family-typescript`; `family-node-server` reaches `family-typescript` and `family-validators`; `family-front-queries` also reaches `family-fetch-client`; the code-model libraries reach `code-model`, and `family-django` also reaches `family-python` (its emitters import `seampact.codegen`: `settings_module.py`, `boundary_module.py`, `urls_module.py`). That is seven libraries, and no per-target edit. Which libraries a `gen-*` crate reaches (`gen-react` must not reach `family-node-server`) is held only by review and by cargo's cycle rule: a per-crate list would add a fifth edit per target.
- **Edits outside a family's crates**, the whole list (`deps.rs` and the workspace `members = ["crates/*"]` need none):
  1. root `Cargo.toml` `[workspace.dependencies]`: one line per new crate;
  2. `crates/generators/Cargo.toml`: one line per crate the registry names;
  3. `crates/generators/src/lib.rs`: one `&STATIC` per target in `registry()`;
  4. the compatibility data, for a target that has a record.

  A brief's checklist names these four. The refusal list needs no edit: it is built from the registry (section 5). `config.target.not-built` stops by itself once the registry has the id.
- **`legacy_names` has one owner: `FIRST_PARTY_TARGETS`** (`seampact-target`). It lists every short id, built or not, and the lookup reads it already. `TargetMetadata.legacy_names` is removed. Its only reader, `crates/cli/src/oracle/generator_registry.rs`, reads `FIRST_PARTY_TARGETS` (a probe's package name is its id). A registry test requires each registered generator's id to be a `FIRST_PARTY_TARGETS` id or a probe's.
- **Module layout of a library**: `frameworks/<id>.rs` per row, one module per printed file kind, and `refusal_code.rs`, as `gen-ts` sets them.
- **Module layout of a target crate**: a target crate holds `target.rs` (the artefact, kind and link constants, the `static` metadata over `TargetMetadata::BASE` or the library's `const fn`, the `TargetDefinition` impl), `generate.rs` (the file list and the one refusal gate), `layout.rs` when `describe` and `generate` share planned names, one module per printed file kind, and `refusal_code.rs`. A form that a `seampact-plan` or library function already refuses is refused through that function, never through a copy.

## 5. Contract follow-ups

These signatures freeze in seam F, before `gen-ts`.

- **Request members** (review input 4).
  - `GenerateRequest`'s fields become private, so a member has one way to be set: `with_<member>(value)` taking the member's own type, `Option` included. The run planning passes an entry's `Option` as it is: `with_mount(entry.mount())`.
  - `GenerateInput` stays the readable view, with public fields and `#[non_exhaustive]`.
  - A new member costs four edits in two crates: the field and setter of the request, the field of the input, the default in the blanket impl, the run planning's call. The probe's `request_echo.rs` changes only when the oracle must see the member.
  - 3.4 adds no request member: a family calls the plan itself (section 2). Metadata gains `refusal_codes` (below).
- **No `typescript` group.** Of the members the review called Node-only, these also serve native targets: `mount` (7 PHP, 14 Python and 5 Kotlin files read it), the framework-route check (PHP, Python and Kotlin), native docs (PHP 1 file, Python, Kotlin) and the hook check (all three). Only `import_specifiers` is Node-only (no native file reads it). It stays one `Option` member, which a code-model family ignores. A group of one member would cost a type and buy nothing. The metadata field `framework_docs_off_fix` also stays; a code-model family sets it to `None`.
- **`parse_options` is a default method** (input 3): `type Options: DeserializeOwned;` and `fn parse_options(&self, raw: Option<&JsonValue>) -> Result<Self::Options, TargetFailure> { Ok(seampact_target::parse_options::<Self::Options>(raw)?) }`. A family overrides it only for cross-field checks.
- **`GeneratedFile::json(path: impl Into<String>, value: &impl Serialize) -> Result<GeneratedFile, TargetFailure>`** (input 5). It writes compact canonical JSON through `seampact_json`, and the writer lays it out (`indented_json`). A value that does not serialize (a non-string key, a non-finite number) is `TargetFailure::Internal`. No family writes JSON layout. The PHP, Python and Kotlin JSON outputs are checked against `indented_json` in the native oracle seam (generators.md section 3).
- **Refusal codes** (input 8).
  - Each family crate has `pub mod refusal_code` with one `pub const` per literal code and `pub const ALL: &[&str]`.
  - The form-derived codes stay `NotGeneratedForm` (`<form>.unsupported`, `seampact-target`), and the lookup codes stay `TargetLookupCode`.
  - `TargetMetadata` gains `refusal_codes: RefusalCodeLists { own: Option<&'static [&'static str]>, shared: &'static [&'static [&'static str]] }`. `own` is the `ALL` of the target's own crate or module; `shared` holds its libraries' lists and `seampact_plan::refusal_code::ALL`. A library's `const fn` sets both from a required `FrameworkRow` field. A target that writes its metadata itself (`gen-ts`, `gen-msw`) extends `TargetMetadata::BASE`, whose `own` is `None`.
  - `seampact-generators` has the unified-list test, from seam F. It concatenates `seampact_target`'s codes, `NotGeneratedForm::ALL`, `TargetLookupCode::ALL`, `seampact_plan::refusal_code::ALL` and the `refusal_codes` of every generator in `registry()`. It first dedupes the shared lists by content: the plan's list and a library's list repeat once per target, and a `const` slice has no fixed address across crates. Then it requires each code to be unique and lowercase dotted, each registered generator's `shared` to include the plan's list, and each generator's `own` to be `Some`. `Some(&[])` is allowed: a target may have no literal code of its own, so a non-empty rule would force fake codes. A code passed to `refuse_inconsistent_ir` is a literal code. One that two families refuse (`schema.ref.unresolved`, `enum.ref.unresolved`, `error.code.undeclared`, `header.name.duplicate`, `response.page.style.missing`, `response.body.missing`) lives in `seampact_plan::refusal_code` with its refusal function, never in a family's own list; `gen-ts` keeps three (`error.code.words`, `errorCode.key.duplicate`, `status.reasonPhrase.unknown`). `Some` is the explicit declaration that cannot be forgotten. The list is built from the registry, so no hand-kept line can be missing. The troubleshooting tables (ADR 0031) read the same lists.
  - Measured: the TS family sources hold 21 distinct literal `code:` strings, or 50 counting templated and constant ones. Most refusals go through `refuseNotGeneratedYet` with a form, whose code `NotGeneratedForm` already has.
- **Internal-error arms** (input 14). A `throw new Error` in a family ports as `return Err(TargetFailure::Internal(..))` with the TypeScript's message. Measured: 27 `throw new Error` sites and 56 `throw` statements in the non-test family sources. The review's 97 counted a wider set; these tables are authoritative. At about 4 code lines each, that is about 220 lines, inside the 2 times budget.
- **`LinkLocation::Relative.path`** (input 13) is free text from `out`. A TypeScript family writes any module specifier through `family_typescript::module_specifier_literal(specifier) -> String` (the JSON string text, a valid JavaScript string literal), never through `format!` with quotes. This holds for a specifier between two of the target's own modules too (`relative_module_specifier`), so every import line has one shape. A code-model family writes it as the code model's string-literal node, escaped by `LanguageRules`. ADR 0031 "External generators" states the rule (this PR).
- **Reviewed shapes taken as given** (inputs 6 and 7, landing in a fix lane): `ArtefactSet::is_on(ArtefactId)`, with the artefact id written once as a target's `ArtefactId` constant, and link kinds in declaration order.

### The layer 3.3 review inputs

| Input | Place |
|---|---|
| 1 const constructors and a `const fn` from a framework table | section 3, seam F |
| 2 budget at 2 times, code lines as measured here | section 7 |
| 3 `parse_options` default method | section 5, seam F |
| 4 request members, setters, the `typescript` group | section 5, seam F: private fields, one setter per member, no group |
| 5 `GeneratedFile::json` | section 5, seam F |
| 6 `ArtefactSet::is_on(ArtefactId)`, 7 link kinds in declaration order | taken as given from the fix lane |
| 8 refusal codes | section 5: per-family `refusal_code` modules, the unified-list test in seam F |
| 9 the probe is not the reference | section 1 |
| 10 per-family edits outside the crate | section 4: five, named in each brief |
| 11 `legacy_names` | section 4: `FIRST_PARTY_TARGETS`, the metadata field removed in seam F |
| 12 probe cases and twins | section 6 |
| 13 `LinkLocation::Relative.path` | section 5, `module_specifier_literal`; the ADR sentence to the lead |
| 14 internal-error arms | section 5, measured |

## 6. The oracle

What exists: the `steps` CLI cases, the `generated` token comparison and its normalisations, manifest version 2 (seam G), the probes. What 3.4 adds:

- **Family cases.** A seam-O script, `scripts/oracle/family-cases.ts`, writes `fixtures/cli/family-<id>-<variant>/` from one table:
  - for each first-party target, a `steps` case per api of `fixtures/reference` (the `tasks*` apis): `generate`, then `check`;
  - its providers linked as a real app links them (servers: `ts` types and `zod` validators; fronts: `fetch` and `ts`);
  - one case per value of each enumerated option (react's query libraries, `rules`, `responses`, ...);
  - one refusal case per compile-clean golden contract whose forms the target refuses (`fixtures/golden/extensions`, `fixtures/golden/bodies`), named `family-<id>-golden-<name>`: no `fixtures/rules` fixture compiles without an error, so none reaches a target.

  The TS side records them; seam O reruns `family-coverage.ts` with pairs.
- **Unbuilt families are not ported, not failures.** On a `family-*` case, a Rust `config.target.not-built` answer counts as not ported: skipped, never a match, as `HalfRun::NotPorted`. So the whole oracle stays green from wave 0. A family's last brief ends with 0 not ported for its `family-<id>-*` cases.
- **`use` strings on both sides.**
  - A case's config names the 1.x package. The TS harness links `packages/targets/codegen-*` as `<root>/node_modules/@seampact/codegen-*`.
  - Before each Rust `argv` step, the Rust harness rewrites every exact 1.x first-party string in the root's config files to its short id, through `FIRST_PARTY_TARGETS`.
  - Linking under the short id instead would shadow the real `zod`, `fastify`, `vue` or `express` package, which the compatibility check reads from `node_modules`.
  - The rewrite shifts columns on the `use` line only. A diagnostic on that line after the value needs a `differences.yaml` entry.
  - The TypeScript names the package in messages (`@seampact/codegen-zod`), the Rust the short id. Before the compare, the Rust harness maps every 1.x first-party package name in stdout and stderr to its short id, through `FIRST_PARTY_TARGETS`, as it maps the generated header. So `differences.yaml` gets no entry per message.
  - In a family case's recorded cli-config results, the harness maps on both sides each JSON string that is exactly a 1.x first-party package name to its short id. Object keys and longer strings are left alone; none holds a package name today.
  - Files: seam O adds `crates/cli/src/oracle/family_use.rs` (the rewrite) and edits `crates/oracle/src/tool_run_cli.rs` (the not-built rule) and `crates/oracle/src/tool_subject.rs` (the stdout and stderr mapping). Seam F owns `crates/cli/src/oracle/generator_registry.rs`, `seampact-target`, `seampact-plan`, `family-typescript`, `crates/generators` and `xtask/src/deps.rs`. The two seams share no file.
- **Probe cases and twins** stay for the run planning. A new probe case or TS twin is added only for a capability no first-party family covers (input 12). A probe case that a family case now covers is kept: it isolates the run planning.
- **The differential check** of the layer 3.2 correctness lens, reusable per family. Seam O commits it as `scripts/oracle/differential.ts`. It runs the TypeScript `runCli` (through `tool-modules.ts`) and the Rust binary with the same argv on a clean copy of the same project, and compares the exit code, stdout, stderr and every written file (the `generated` comparison for generated files). Each family's correctness lens runs it on `examples/*` and on the option matrix of the family's options type.
- **Code-model phase (seam NO).**
  - The 1.x native generators' outputs are recorded once, by their runtimes (`php`, `uv`, `gradle`, as their CI jobs run them), into `fixtures/expected/native/<id>/<case>/`.
  - `.php`, `.java` and `.kt` compare as token streams, whitespace aside. `.py` compares as Python tokens with INDENT and DEDENT, so wrapping inside brackets is free and indentation is kept.
  - The recorded trees are the TS side of those cases.
  - **Re-record trigger.** Seam NO adds a job to its lane workflow. When a change touches a 1.x generator source under `php/`, `python/` or `jvm/`, the job reruns that generator on the native cases and fails on any difference from the recorded tree. The fix is a re-record commit in the same PR, so the fixtures never drift from 1.x.

## 7. Budget

- The ratio is code lines as measured here (Rust without blanks, docs or inline tests) against TypeScript function lines. Layer 3.3 came in at writer 865/488 = 1.8, generate 3,469/1,530 = 2.3 and cli-config about 2.2, against 0.9 priced. Families are budgeted at **2 times**.
- TypeScript phase: 12,232 function lines, about 24,500 code lines.
- Code-model phase, in non-blank native lines (one metric, `families/native.tsv`): 14,893 generator lines, the runtimes and the native CLI entry points excluded. The Python and Kotlin planning twins (774 + 570 = 1,344) are not ported again, which leaves 13,549 lines: **about 27,000 code lines**. The PHP share of the planning is ported, not removed, unless it matches a TypeScript plan function. The Python and Kotlin declaration-building twins, about 1,500 lines that seam NC sizes, bring it down to about 24,000.
- The `Internal` arms are inside the ratio (section 5). Each brief's hand-back records its measured ratio. A family above 2.5 stops for the lead before its next brief.

## 8. Seam PRs, coverage tables and briefs

**Coverage.**

- `scripts/rust/family-coverage.ts` writes `families/<crate>.tsv` (columns of passes.md section 6, the file column relative to `packages/`) and `families/native.tsv` (crate, file, non-blank lines).
- It reuses `cutBriefs`, `coverageTable` and `listTypeScriptFunctionRanges`, and prints the throw and code counts per crate.
- No case runs a family yet, so every pair count is 0 and the cut follows source order. Seam O adds the pairs (`CoverageProbe` over the family cases) and reruns it, and the rerun's TSV wins over the tables below.
- `trace.ts` gains `FAMILY_TABLES_DIR` with its source root `packages` (seam O).
- Rerun: `node --experimental-transform-types --no-warnings --import ./scripts/ir-models/register.ts scripts/rust/family-coverage.ts`.

**Seam PRs.**

| Seam | Level | Holds | After |
|---|---|---|---|
| F, family contract (`family-seam`) | N5 | section 5 in `seampact-target` (private request fields and setters, the const constructors, `parse_options` default, `GeneratedFile::json`, `refusal_codes`, `legacy_names` removed); `seampact-plan` with its `refusal_code` and the four helpers whole (34 lines, `mounted_base_paths` moved); `family-typescript` whole (81 lines and `module_specifier_literal`); the unified-list test; the library-edge table of `deps.rs`; the per-family edit checklist in `crates/generators/README.md`; the files named in section 6 | the review-input fix lane |
| O, family oracle (`family-oracle`) | N3 | the family cases and their script, the package linking, the Rust `use` rewrite, the not-built rule and the message mapping (the files of section 6), `differential.ts`, `FAMILY_TABLES_DIR`, the coverage rerun with pairs | wave 0, beside F |
| PV, PN, PF, PQ, the plan parts | N5, small | the part's types and signatures in new modules of `seampact-plan`, its codes, the final file split of the library | before the library's first brief |
| NC, code model (`code-model-seam`) | N5 | `code-model` (tree, api-declarations builder, printer, `LanguageRules` for PHP, Python and Java), `code-model` in the `deps` base list, the native plan parts, the split of `native.tsv` into planning, builder and idiom rows | after the last TS brief |
| NO, native oracle | N3 | section 6, code-model phase | beside NC |

**Briefs**, in gain order, about 1,000 function lines each. A brief names its rows with `rg '^<n>\t' docs/maintainers/rust-design/families/<crate>.tsv`, in the "files under" and "name file.ts:a-b" shape of `context-pack.py`. It also names the oracle command `cargo xtask oracle --tool cli 'cli/family-<id>-*'` (the glob matches the case path, `cli/` included), the TS tests of its files, the edit checklist of section 4, and the plan part it reads. A server brief (N4, S1, S2) checks the runtime from the `version` of the installed runtime's stub `package.json`, which the request's `installed_runtimes` carries (a Rust generator does no file I/O), and every brief reads the stub `package.json` files the compatibility check reads; the case trees hold them already.

| Brief | Crates (TSV briefs) | Function lines | Reached by |
|---|---|---|---|
| T1 | `gen-ts` | 949 | every `family-ts-*` case; the `types` link of every later case |
| V1 | `family-validators` and the validators part of `seampact-plan` | 1,000 (179 and 821) | after PV: the validators plan and printing |
| V2 | `gen-zod`, `gen-yup`, `gen-class-validator` | 1,103 | `family-zod-*`, `-yup-*`, `-class-validator-*` |
| N1, N2, N3, N4 | N1 the node-server part of `seampact-plan` with `template` of `route-table-source` (45 lines, in N2's table brief); N2 to N4 `family-node-server` briefs 1 to 3; after PN | 755, 949, 939, 694 | N4 ends with the hono and express modules: `family-hono-*`, `family-express-*` |
| S1 | `gen-fastify`, `gen-nestjs`, `gen-nextjs`, `gen-adonis` | 928 | their cases |
| S2 | `gen-msw` | 556 | `family-msw-*` |
| F1 | the fetch-client part of `seampact-plan`, `family-fetch-client` (with axios), `gen-fetch`, after PF | 1,147 (820, 30 and 297) | `family-fetch-*`, `family-axios-*`; the `client` link |
| Q1 | the front-queries part of `seampact-plan` and `family-front-queries`, with the `FrontFramework` table and the shared TanStack hooks half, after PQ | about 1,050 (299 and 728, with the hooks half) | none alone |
| Q2 | `gen-react` | about 910 | `family-react-*` |
| Q3 | `gen-vue`, `gen-angular` | about 1,135 | `family-vue-*`, `family-angular-*` |

That is 13 TypeScript briefs. The code-model phase is cut from `native.tsv`, with the planning twins removed: 14 briefs over 13,451 lines, listed in [code-model.md](code-model.md) section 5.

## 9. Wave plan

At most four cargo lanes at once; one PR per brief; port lanes N2 (orchestrator.md "Rust port").

- **Wave 0**: seam F (N5) and seam O (N3) in parallel.
- **Wave 1**: T1. Then an Opus pattern review of T1, before any other family brief: it is the reference to copy, and its findings amend this note.
- **Wave 2**: PV, then V1 and V2 in parallel (V2's adapters stub on V1's signatures from PV); PN beside them.
- **Wave 3**: N1 to N4 in order, PF beside them, then F1 beside N4.
- **Wave 4**: S1 and S2 in parallel, PQ, then Q1, then Q2 and Q3 in parallel.
- **Layer review of the TypeScript phase**; then NC and NO, then the code-model briefs in the order of section 1, with at most four at once; **layer review** at the end.
- A lane rebases on `feat/rust-core` between briefs and reruns the whole oracle.

## 10. PORTING.md and docs

- PORTING.md section 2, the `s.replace` row: the Rust column becomes `seampact_js::replace_first(text, pattern, to)`, the first match only, with `$$`, `$&`, `` $` `` and `$'` in `to` substituted as JavaScript does.
- PORTING.md section 4: the family cases and the `use` rewrite. Section 8: the gate's `deps` and `release` steps, which it ran already and the section did not list (this PR).
- [generators](generators.md) section 9: its checklist is decided here (this PR).
- [generators](generators.md) section 2: the plan-member line now says a family calls `seampact-plan` itself and the request has no plan member; the `exec` protocol's plan is decided with `exec` after parity (this PR).
- [rust-rewrite.md](../rust-rewrite.md) "Generators": a family calls `seampact-plan` with its options and links (this PR).
- ADR 0031 "External generators": a link location path is free text from the app config, and a generator writes it only as an escaped string literal (this PR).
- ADR 0031 "Bytes that change once": one code model and printer replace the three 1.x printers, compared as tokens until each language's formatting PR (this PR).

## Spike evidence

A scratch cargo project on the repository toolchain (1.99.1), with path dependencies on `seampact-target`, `seampact-ir` and `seampact-json` and the repository's `Cargo.lock`, built with two jobs; deleted after the note.

| Check | Result |
|---|---|
| A `const fn node_server_metadata(&FrameworkRow) -> TargetMetadata` with `..TargetMetadata::BASE`, called in a `static` initializer | compiles; the registry's `&dyn Generator` over `static KOA: NodeServer { framework: &KOA_FRAMEWORK }` reads id `koa`, its artefacts and `CompatibilityKey::Server` |
| An artefact slice literal of `const fn` calls inside that `const fn` | `E0716` (temporary dropped while borrowed); a named `const` slice chosen by the function compiles |
| Const constructors `on`, `off`, `needing`, `from_compatibility` | `const fn` over `ArtefactDeclaration` and `LinkNeed` as they are; `Option` matched in a `const fn` |
| `#[serde(flatten)]` of a shared options struct with `deny_unknown_fields` on both, through `seampact_target::parse_options` | an unknown key is `options.invalid` at pointer `""` instead of `options.unknown` at `/nope`; an out-of-range integer loses its pointer (`""` instead of `/thresholdBytes`); the plain struct keeps both |
| A `#[non_exhaustive] pub struct` written by a struct expression in another crate (the freeze review's rustc probe) | `E0639`: so the plan structs are plain public data |
| A code-model `if` with a `return` printed by one function under three `LanguageRules` (5 fields) | PHP `if (...) {` with 4 spaces and `}`, Python `if ...:` with no close, Java with 2 spaces; the condition's text is language-specific, so expressions (null test, variables) need model nodes, not rules alone |
