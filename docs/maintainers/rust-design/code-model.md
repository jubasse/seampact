# Rust design: the code model and the native families

Seam NC of the 2.0.0 port ([families](families.md), sections 1, 3 and 4): the shapes the PHP, Python and Java generators code against. It fixes the tree, the printer and its `LanguageRules`, the api-declarations builder's signature, the native plan parts' types, the crate edges and the brief cut. A brief uses these shapes as given; a gap goes to the lead. The native outputs keep the 1.x layout: the ADR 0031 blank-line and width rules come once per language after parity, and until then the oracle compares the native outputs with the 1.x ones as tokens (Python with its indentation).

## 1. Decisions

| Id | Choice | Reason | Binds |
|---|---|---|---|
| P1 | The node-server shape: a `<Language>FrameworkRow` (plain data), `const fn <language>_server_metadata(&<Language>FrameworkRow) -> TargetMetadata`, a `<Language>Framework` holding the metadata and the row's functions, and one adapter `<Language>Server { framework: &'static <Language>Framework }` implementing `TargetDefinition`. The row struct lands in the library's first brief, before its first target. `gen-spring-boot`, the only Java target, has no library: its `target.rs` writes one `static` over `TargetMetadata::BASE`. | One shape per library; two of the four TypeScript libraries prove it. | `family-php/src/php_framework.rs` and `php_server.rs`; `family-python/src/python_framework.rs` and `python_server.rs`; each `gen-<id>/src/target.rs` holds its row and its `static`. |
| P2 | One `seampact-plan` crate; the native server planning lands as the module `server_forms` (types frozen here, bodies in brief NP1), tests inline as in the rest of the crate. A plan type never names a language: no identifier, type text or file name of a language; the language's names come from `code-model` naming over the plan's IR names. | A crate split moves files another lane edits and buys nothing before the native parts exist; reconsider when the crate passes 10,000 code lines. The TypeScript names already in the plan (`type_script_identifier`, `queries/query_plan.rs`) are the known exception, moved by the structure lane, never copied. | `crates/plan/src/server_forms.rs` and `server_forms/`. |
| P3 | The library's `const fn` owns every metadata literal: `ir_support` (versions, revision, `KINDS`, features), `refusal_codes.shared` (`seampact_plan::refusal_code::ALL`, `seampact_code_model::refusal_code::ALL` once it has codes, the library's `ALL`), runtime packages and boot checks. A row gives only what differs per target. | A language set would multiply the 8 full literals of today. | The three native `const fn`s; no `gen-*` of a native family writes `IrSupport` or `RefusalCodeLists`. |
| P4 | `TargetDefinition::Options` loses its `DeserializeOwned` bound and `parse_options` its default body; a target whose options derive `Deserialize` calls `seampact_target::parse_options` in one line. Native options never derive `Deserialize`: they are read by the shared option readers of `seampact-plan` and the library. | A derive that never runs is dead code three languages would copy. | `seampact-target` and the 18 TypeScript targets (structure lane B, before the first native target brief); native options types. |
| P5 | An enumerated option is read straight into its enum by one generic reader over a `&'static [(&'static str, E)]` table, with an optional form (`Option<E>`) that has its own refusal code. No `&'static str` round trip, no `Internal` arm. | Three copies of the arm today (m10); PHP adds four enumerated options (`responses`, `rules`, `etag`, `handlerAccess`). | `seampact_plan::target_options` (structure lane B, after the option-fix lane); the PHP, Python and Spring option readers. |
| P6 | One own-options point per kind: the row lists the target's own keys (`own_option_keys`), the library refuses every key that is neither shared nor own, and hands the own members, raw, to the row's `generate` function, which reads them with the shared readers. | No generic adapter, no strip-and-reparse; the unknown-key refusal stays whole. | Every native row; NestJS and the fronts move to it in lane B. |
| P7 | A native target embeds no runtime text. A runtime class it names is a row of its library's `RuntimeClasses` idiom table; a library unit test reads `php/*/runtime/`, `python/*/src/**/runtime/` and the Spring runtime sources and fails on a name with no class. Printed code is a code-model tree, never an embedded template. | The 1.x generators named runtime classes after an `is_file` check at run time; the test moves that check to the build, where a runtime rename is seen. The native oracle's trigger paths (seam NO) list the runtime directories. | Each native library's `idioms.rs` and its test. |
| P8 | The crate that holds the code traces it; no cross-crate `merged:` lines. A Python or Kotlin planning twin is a `skip:` line in its own crate pointing to the `server_forms` function that ports the PHP. Native lines are `<rust path>#<fn>\t<php, py or kt file>#<function>`, checked once `scripts/rust/trace.ts` lists the functions of those languages. | One owner per line; the reader of a trace finds the code where it says. | Every native crate's `trace.tsv`; PORTING.md gets one sentence. |
| P9 | A library re-exports only what a `gen-*` crate reads; a test that needs an internal stays a `#[cfg(test)] mod tests` beside it, and `tests/` uses the public API only. | Three languages copy the surface (`family-node-server` re-exports 110 names, 75 for its own tests). | `code-model`'s `lib.rs` (section 3); the native libraries. |
| P10 | One generate prelude per library, `<language>_generate_prelude`, which plans the kept forms and the layout and returns `Collected`; one import builder for every language: an `Import` node of the tree, printed under the language's `ImportSyntax`. No family writes an import line as text. | The front prelude is copied three times (F4) and the import line five (F1); a language would add a sixth. | `code-model` `Import`; each native library's `generate_prelude.rs`. |
| Front API | A library's generate is three steps: `plan` returns `Collected<Plan>` and never fails on a user fault; the target adds its refusals to `Collected.refusals` through `&mut Vec<Refusal>`; one gate, `refusal_gate(collected) -> Result<Plan, TargetFailure>`, is its own step. No closure parameter. | The validators plan has the shape already (`plan_validators_collecting_refusals`); a closure hides the order of the refusals. | The native libraries now; `family-front-queries` in lane B (m8). |

Go and Rust targets print text and run their official formatter (`gofmt`, `rustfmt`), as TypeScript does over oxc; the code-model tree stays for the class-based languages (PHP, Python, Java).

## 2. Crate edges

- `seampact-code-model` (`crates/code-model`) depends on `seampact-ir`, `seampact-naming`, `seampact-plan`, `seampact-target` and `seampact-diagnostics`. It is in the base list of `xtask/src/deps.rs`: every library and target may reach it.
- Library rows of `deps.rs`: `family-django` reaches `family-python`. `family-php` and `family-python` reach only base crates. Spring has no library.
- No `gen-*` reaches another `gen-*`; no native crate reaches `seampact-generate`, a pass crate, `cli` or `cli-config`.
- A new language adds, once, its writer extension row (`crates/writer/src/finish_files.rs`: `.php`, `.py`, `.java`, with the language's header comment); a native target costs the four edits of `crates/generators/README.md`.

## 3. The code model

Public surface (`crates/code-model/src/lib.rs`): the tree, `print_source_file`, `print_statements`, `print_expression`, `print_arguments`, `print_type_use`, `string_literal`, `fits`, `LanguageRules` with its syntax types and `PHP`, `PYTHON` and `JAVA`, `TypeMapping`, `PhpClassFile`, `identifier_of`, `member_identifier_of`, and the builder `build_api_declarations` with its input and output types. `CodeLanguage` (`Php`, `Python`, `Java`) lives in `seampact-target`, not here. The language-neutral parts (tree, printer, builder, `PhpClassFile`, naming) take a `&LanguageRules`; what only PHP uses lives under `languages/php/` (its rules, `PHP_TYPES` and the `php_*type*` helpers, the expression constructors `variable`, `static_call` and the like, and the float writer).

**Tree** (`tree.rs` and `tree/`): plain public data, built by struct expressions in the families.

- `SourceFile { namespace: Option<String>, doc: Vec<String>, import_groups: Vec<Vec<Import>>, items: Vec<Item> }`; `Item::{Declaration(Declaration), Function(Method)}`; `Import { path: String, alias: Option<String>, kind: ImportKind }` (`ImportKind::{Class, Function}`); the groups print one blank line apart.
- The tree does not assume that every declaration lives in a class: a file holds items, and a function is an item of its own, so a later language with structs, tags and free functions extends `Item` and `DeclarationKind` instead of reshaping the tree. Such a language may also take the TypeScript path (text and its own formatter); no rule of it is written before a consumer.
- `Declaration { kind: DeclarationKind, name, doc: Vec<String>, attributes: Vec<Attribute>, visibility: Option<Visibility>, modifiers: Vec<Modifier>, extends: Vec<TypeUse>, implements: Vec<TypeUse>, members: Vec<Member> }`; `DeclarationKind::{Class, Interface, Record, Enum { backing: Option<TypeUse> }}`.
- `Member::{Constant(Constant), Field(Field), Method(Method), EnumCase(EnumCase)}`; `Method { name, doc, attributes, visibility, modifiers, parameters: Vec<Parameter>, returns: Option<TypeUse>, body: Option<Vec<Statement>> }` (`None`: abstract or interface method); `Parameter { name, type_use, default, visibility, modifiers }` (a visibility promotes a PHP constructor parameter).
- `Statement::{Expression, Return(Option<Expression>), Assign { target, value }, If { condition, then, otherwise }, Throw, BlankLine}`; `Statement::{Comment, ForEach, ForEachEntry, Continue}` are public too.
- `Expression::{Name, Variable, This, StringLiteral, Integer(i64), Boolean(bool), Null, Member { target, name }, StaticMember { class, name }, Call { callee, arguments }, New { class, arguments }, IsNull, IsNotNull, Not, Binary { left, operator, right }, List, Map, Conditional}`; `Argument { name: Option<String>, value }`; `BinaryOperator::{And, Or, Equal, NotEqual}`.
- Also public: `Item::Script`; `ContractClassInput` with `BoundaryNames`. PHP-only expression forms, which a printer under another language's rules writes the PHP way: `Expression::{Number, ExportedString, Index, Spread, Parenthesized, Coalesce, Concat, InstanceOf, Throw, Array, Closure, Interpolated, Logical, Match, Append, NewOnePerLine}` with `Closure { modifiers, parameters, returns, body: ClosureBody }`, `InterpolatedPart`, `LogicalOperator`, `MatchArm`.
- Naming helpers: `identifier_of(&LanguageRules, segments, role, status)` and `member_identifier_of(&LanguageRules, wire_name, code_name)` write an identifier under the language's naming; `short_name_of(&LanguageRules, class_name)` splits at the language's `namespace_separator`; `identity_of(&Operation)`; `PhpClassFile::new(&LanguageRules, class_name)` is the import-and-alias table of one file, and `PhpClassFile::unimported_type_name(class_name)` writes a class fully qualified where the file does not import it; `ApiDeclaration.names` keeps the `PhpClassFile` of the declaration. `ApiLayout::new(ir, rules, namespace, kept, refusals)` keeps the rules it names classes with (`layout.rules()`); `api_interface_declaration(rules, ...)` takes them too.
- `UnimportedNames` (crate-private, `api_declarations/file_names.rs`): the `TypeNames` of a file that imports nothing, each class written fully qualified through `PhpClassFile::unimported_type_name`.
- Route helpers (`route_helpers.rs`): `claim_route_helper_classes` claims `RouteHelperClasses { route_names, urls }` in the layout; `route_helper_declarations(&RouteHelpersInput)` builds the `<Api>RouteNames` and `<Api>Urls` classes.
- Nette array writer (`printer/php_forms.rs`): `Expression::Array { layout: ArrayLayout::{Wrapped, OnePerLine, Inline, Exported}, entries: Vec<ArrayEntry> }`, printed as Nette's dumper writes a PHP array.
- `TypeUse::{Named { name, arguments }, Nullable(Box<TypeUse>)}`; `Attribute { name, arguments: Vec<Argument> }`; `Visibility::{Public, Protected, Private}`; `Modifier::{Final, Abstract, Readonly, Static}`.

**`LanguageRules`** (`language_rules.rs`, consts in `languages/php/rules.rs`, `python.rs`, `java.rs`): `Copy` data, one `const` per language. Fields: `language` (the `CodeLanguage`, which names the `seampact-naming` language), `indent_width`, `line_width`, `file` (`FileSyntax { opening, namespace_keyword, namespace_separator, extension }`), `declaration_gap`, `declaration_blocks` and `control_blocks` (`BlockSyntax::{BracesOnNextLine, BracesOnSameLine, Colon}`), `terminator`, `line_comment`, `doc_comment` (`DocCommentSyntax::{Block { open, line, close }, Docstring}`), `string_escapes` (`StringEscapes::{Php, Python, Java}`), `keywords` (`null`, `true`, `false`, `this`, `new`, `throw`, `else`, `pass`), `operators` (`and`, `or`, `not`, `equal`, `not_equal`, `identical_null`, `not_identical_null`, `member`, `static_member`), `variable_sigil`, `modifiers` (`ModifierSyntax::{Keywords, Unwritten}`), `attributes` (`AttributeSyntax { open, close, grouped_on_parameters }`), `named_argument` separator, `types` (`TypeSyntax { nullable, generic, position, return_position }`), `imports` (`ImportSyntax::{Use, PythonImport, JavaImport}`), `methods` (keyword, receiver). `rules.with_indent_width(n)` is the per-entry `indent` option. The 1.x values: PHP 4 spaces within 120 (Nette `PsrPrinter`), Python 4 within 120 (ruff), Java 4 within 100 (JavaPoet with the 1.x default).

**Printer** (`printer.rs`): `print_source_file(&SourceFile, &LanguageRules) -> String` and `print_statements(&[Statement], depth: usize, &LanguageRules) -> String`. Infallible; LF; one trailing newline. Layout of 1.x: consecutive members of one kind (constants, fields, enum cases) sit together, a method or a change of kind follows one blank line; a statement's blank lines are the tree's `BlankLine`s. The writer adds the generated header.

**Strings** (`string_literal.rs`): `string_literal(text, StringEscapes) -> String`. PHP as Nette's dumper: single quotes escaping `'` and a backslash before `'`, `\` or the end; double quotes with `\n`, `\r`, `\t`, `\e`, `\\`, `\$`, `\"` and `\u{..}` once a control character appears. Python as `printer.py` (ruff's quote choice, ASCII only). Java as JavaPoet: double quotes, `\"`, `\\`, `\b`, `\t`, `\n`, `\f`, `\r`, other controls `\u00XX`.

**Type mapping** (`type_mapping.rs`): `TypeMapping { string, integer, number, boolean, formats: &[(format, type)], list, map }`, one `const` per language; brief NL adds `map_type_use(&seampact_ir::TypeUse, &TypeMapping, ...) -> Result<TypeUse, TargetFailure>` and the PHP row (`PhpTypes.php`), Y1 the Python row, J1 the Java row (`JavaTypes.kt`).

**Naming**: PHP and Java names come from `seampact-naming` (`Language::Php`, `Language::Java`) in brief NL. Python has no language in `seampact-naming` yet: brief Y1 needs `Language::Python` there first.

**PHP-family builder** (`api_declarations.rs`):

```rust
pub fn build_api_declarations(
    input: &ApiDeclarationsInput<'_>,
) -> Result<Collected<ApiDeclarations>, TargetFailure>;

pub struct ApiDeclarationsInput<'run> {
    pub ir: &'run ContractIr,
    pub kept: &'run KeptForms,
    pub rules: &'run LanguageRules,
    pub types: &'run TypeMapping,
    pub idioms: &'run DeclarationIdioms,
    pub target: TargetId,        // named by the refusals
    pub layout: &'run ApiLayout, // class names, with the identities the target claimed
}
pub struct ApiDeclarations { pub declarations: Vec<ApiDeclaration> }
pub struct ApiDeclaration { pub role: DeclarationRole, pub declaration: Declaration, pub namespace: Option<String>, pub imports: Vec<Import>, pub names: PhpClassFile }
pub enum DeclarationRole { Schema(SchemaId), Enum(EnumId), Error(ErrorCode), ErrorBase, OperationPart { operation: OperationId, part: OperationPart }, Identity { identity: IdentityId, part: IdentityPart } }
pub enum IdentityPart { Hook, Credentials, Principal, PrincipalMembers }
pub enum OperationPart { Input, Path, Query, Headers, Response(u16), Result, Errors, Page, Scopes }
pub struct DeclarationIdioms {
    pub record_form: RecordForm,
    pub enum_form: EnumForm,
    pub exception_base: &'static str,
    pub validation_attributes: fn(&Refinements) -> Vec<Attribute>,
    pub handler_access: HandlerAccessForm, // OnInput | OnRequest
    pub exception_interfaces: &'static [&'static str],
    pub native_page_classes: &'static [(&'static str, &'static str)], // (paging style id, class)
    pub authenticate_hook: &'static str,
    pub authenticate_call: &'static str,
    pub hook_registration: &'static str,
}
pub enum RecordForm { Record, PromotedConstructor, DecoratedClass(&'static str) }
pub enum EnumForm { Backed, Base(&'static str) }
```

An `ApiDeclaration` carries its file's `namespace` and `imports`, because the `use` lines of a printed file cannot be recovered from the tree. The target claims the identities in `ApiLayout` before it builds (`claim_identities`, with its own namespace), and the builder declares only the claimed ones. The builder is the PHP-family builder, shared by the three PHP targets; it refuses any other `record_form` or `enum_form` by name, and a family whose declaration shapes differ (Python's one-module dataclasses and aliases in `family-python`, Spring's records, nested sealed arms and annotation types in `gen-spring-boot`) builds its own tree over the code model instead of extending it. Every family reads the IR facts that are not a shape (`enum_case_segments`, `type_identifier`, `NameClaims`, `access_identity`, `is_signed`, `schemes_of`, `principal_schema`, `endpoints_owner`) from `crates/code-model/src/contract_facts.rs`, never a private copy; the layout and file types (`ApiLayout`, `PhpClassFile`) are PHP's, and Java and Python keep theirs (`JavaFile`, `python_import_groups`).

## 4. Native plan parts

`seampact_plan::server_forms`: the planning every native family shares, ported once from PHP.

- `PendingForm` (the 25 forms of `PendingForm.php`), `Delivery::{ContractNeed, Consumer, AfterOneZero, LaterThanOneZero}`, `FormArrival::{InRelease(&'static str), Later(Delivery)}`, `FormRelease { form, arrival }`; a target's releases are a `&'static [FormRelease]` of its row.
- `AccessKind::{Public, Optional, Identity, Signed}` with `as_str`; brief NP2 adds `access_kind_of(&ContractIr, &Operation) -> AccessKind`.
- `KeptForms { operations: Vec<KeptOperation>, objects: Vec<SchemaId>, enums: Vec<EnumId>, errors: Vec<ErrorCode>, response_headers: IndexMap<OperationId, Vec<StatusHeaders>> }`, `KeptOperation { index, operation_id }`, objects, enums and errors sorted as 1.x (`ksort`, byte order).
- `ResponseHeaderEntry { name, value: ResponseHeaderValue::{Text(String), SuccessorLink { path, rel }, EntityTag { field }} }`, `StatusHeaders { status, entries }`.
- `plan_kept_forms(&ContractIr, &KeptFormsRequest<'_>) -> Result<Collected<KeptForms>, TargetFailure>`, `KeptFormsRequest { target: TargetId, releases: &[FormRelease] }`; a stub until NP1.
- `refuse_pending_form(form_code: &str, description: &str, &IrLocation, FormArrival, TargetId, fix: &str) -> Refusal`: the 1.x code `<form_code>.unsupported` and message ("<description> is not generated by the <target> target yet: <arrival>."), ported here.

## 5. The native table and the brief cut

`families/native.tsv` gives each native file its non-blank lines, its role and its brief, written by `scripts/rust/family-coverage.ts` from `NATIVE_FAMILIES` (a default cut per family, the exceptions by file). Roles: `planning` (`seampact-plan` `server_forms`; a Python or Kotlin twin is `skip`), `builder` (the `code-model` builder, or the idioms over it in a later language), `language` (`code-model` rules, naming and type mapping), `idiom` (the family library), `target` (a `gen-*` crate), `not-ported` (the 1.x golden-tree helper, the installed Django app). Lines: planning 3,077 (1,344 of them twins), builder 2,436, language 944, idiom 1,706, target 6,632, not ported 98; 13,451 lines in 14 briefs.

| Brief | Crates | Rows (`native.tsv` brief column) | Lines | Plan part | Oracle glob |
|---|---|---|---|---|---|
| NP1 | `seampact-plan` | `KeptForms`, the pending forms, `IrPlace`, `Refusals` | 1,087 | `server_forms::plan_kept_forms` | none (no target yet; unit tests) |
| NP2 | `seampact-plan` | handler forms, response headers, redacted members, sort keys, route helpers, access kind, placeholders, integer step | 646 | `server_forms` | none (unit tests) |
| NL | `code-model`, `family-php` | PHP printer rules, names, types; the PHP idioms, options and row | 640 | none | none (unit tests) |
| NB | `code-model` | the PHP declaration building | 1,118 | reads `KeptForms` | none (unit tests) |
| L1 | `gen-laravel` | every Laravel file | 1,235 | none | `cli/native-laravel-*` |
| S1 | `gen-symfony` | bundle, input constraints, schema constraints, number bounds | 955 | none | `cli/native-symfony-*` |
| S2 | `gen-symfony` | the rest; registers `symfony` | 730 | none | `cli/native-symfony-*` |
| AD | `gen-api-platform`, `family-django` | API Platform; the Django emitters | 846 | none | `cli/native-api-platform-*` |
| Y1 | `code-model`, `family-python` | Python printer rules and names; Python declaration idioms | 887 | none | none (unit tests) |
| Y2 | `family-python` | the Python idioms (Pydantic, routes, placement, docs, deadlines) | 876 | none | none (unit tests) |
| F1 | `gen-fastapi`, `gen-ninja` | FastAPI and Ninja | 873 | none | `cli/native-fastapi-*`, `cli/native-ninja-*` |
| F2 | `gen-drf` | DRF | 1,285 | none | `cli/native-drf-*` |
| J1 | `code-model`, `gen-spring-boot` | Java layout and types; the Spring declaration idioms | 1,138 | none | none (unit tests) |
| J2 | `gen-spring-boot` | the Spring target | 1,135 | none | `cli/native-spring-boot-*` |

The order is section 1's: NP1, NP2, NL and NB first (PHP holds the most complete planning), then the PHP targets, then Python, then Spring; at most four at once. The oracle globs follow seam NO's case names (`cli/native-<id>-*`) unless its report renames them. Before the first target brief (L1): the structure lane's P4 and P5, and `scripts/rust/trace.ts` reading PHP, Python and Kotlin functions (P8).
