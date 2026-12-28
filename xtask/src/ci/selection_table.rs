//! The selection table of the fast tier: what a touched path needs checked. Data only.
//!
//! The first row whose pattern matches a path wins; a path no row matches selects everything. Beside
//! its row, a path also selects the tests of the crates that name it in their sources.

/// A sample app the fast tier builds with the binary of the change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    /// The Hono app.
    Node,
    /// The React app over `TanStack` Query.
    React,
    /// The `FastAPI` app.
    Fastapi,
    /// The Laravel app.
    Laravel,
    /// The Spring Boot app: one jar built and booted.
    Spring,
}

impl Family {
    /// The name `ci app` takes and `ci plan` writes.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::React => "react",
            Self::Fastapi => "fastapi",
            Self::Laravel => "laravel",
            Self::Spring => "spring",
        }
    }
}

/// A runtime published for apps of one language, with its own workspace and its own later job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Runtime {
    /// The crates below `rust/`.
    Rust,
    /// The modules below `go/`.
    Go,
}

impl Runtime {
    /// The name `ci plan` writes.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust-runtime",
            Self::Go => "go-runtime",
        }
    }
}

/// The nextest run a path asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestScope {
    /// No test of its own; its readers still run.
    Nothing,
    /// The crate holding the path and the crates that depend on it.
    Crate,
    /// Every crate.
    Workspace,
}

/// The oracle run a path asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OracleScope {
    /// No run.
    Nothing,
    /// Every fixture and tool case; one half alone for a lone pass crate of [`PASS_HALVES`].
    Everything,
    /// The cases of these tools.
    Tools(&'static [&'static str]),
    /// The fixtures of the directory below `fixtures/` that holds the path.
    FixtureDirectory,
}

/// The vitest run a path asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VitestScope {
    /// No run.
    Nothing,
    /// The package holding the path.
    Package,
    /// This directory, whatever file of it the path is.
    Directory(&'static str),
    /// Every TypeScript test: longer than the fast tier allows, so left to the night run.
    NightRun,
}

/// One row: paths and what they select.
///
/// A pattern ending in `/` matches what is below that directory, `*.<extension>` any such file, and
/// anything else that one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub paths: &'static [&'static str],
    pub tests: TestScope,
    pub oracle: OracleScope,
    pub apps: &'static [Family],
    pub vitest: VitestScope,
    pub runtimes: &'static [Runtime],
}

/// Every app, in the order `ci plan` writes them.
pub const ALL_APPS: &[Family] = &[
    Family::Node,
    Family::React,
    Family::Fastapi,
    Family::Laravel,
    Family::Spring,
];

/// The apps a change of the compiler core is checked on.
const CORE_APPS: &[Family] = &[
    Family::Node,
    Family::Laravel,
    Family::Fastapi,
    Family::Spring,
];

/// What a path no row matches selects.
pub const EVERYTHING: Row = Row {
    paths: &[],
    tests: TestScope::Workspace,
    oracle: OracleScope::Everything,
    apps: ALL_APPS,
    vitest: VitestScope::NightRun,
    runtimes: &[Runtime::Rust, Runtime::Go],
};

/// A row that selects nothing, which the other rows start from.
const NOTHING: Row = Row {
    paths: &[],
    tests: TestScope::Nothing,
    oracle: OracleScope::Nothing,
    apps: &[],
    vitest: VitestScope::Nothing,
    runtimes: &[],
};

/// The pass crates the oracle can check alone, with the name of their half.
pub const PASS_HALVES: &[(&str, &str)] = &[
    ("crates/pass-tree-schemas", "tree.schemas"),
    ("crates/pass-tree-nodes", "tree.nodes"),
    ("crates/pass-access-identity", "access.identity"),
    ("crates/pass-access-rights", "access.rights"),
    ("crates/pass-derive-wire", "derive.wire"),
    ("crates/pass-derive-errors", "derive.errors"),
];

/// A row for crates tested with their dependents.
const fn crates(
    paths: &'static [&'static str],
    oracle: OracleScope,
    apps: &'static [Family],
) -> Row {
    Row {
        paths,
        tests: TestScope::Crate,
        oracle,
        apps,
        ..NOTHING
    }
}

/// A row that runs no test and no oracle of its own.
const fn apps_only(paths: &'static [&'static str], apps: &'static [Family]) -> Row {
    Row {
        paths,
        apps,
        ..NOTHING
    }
}

/// A row for TypeScript packages: their vitest and their family's app.
const fn package(paths: &'static [&'static str], apps: &'static [Family]) -> Row {
    Row {
        paths,
        apps,
        vitest: VitestScope::Package,
        ..NOTHING
    }
}

/// The directory of the consumer scripts, whose unit tests run on any change below it.
const CONSUMERS: &str = "scripts/consumers";

/// Below it, a path that selects no app belongs to a target only the night run builds.
pub const CONSUMER_TARGETS: &str = "scripts/consumers/targets/";

/// A row for consumer scripts: their vitest and the apps they build.
const fn consumers(paths: &'static [&'static str], apps: &'static [Family]) -> Row {
    Row {
        paths,
        apps,
        vitest: VitestScope::Directory(CONSUMERS),
        ..NOTHING
    }
}

/// A row for fixtures: the oracle on their directory, and the apps built from them.
const fn fixtures(paths: &'static [&'static str], apps: &'static [Family]) -> Row {
    Row {
        paths,
        oracle: OracleScope::FixtureDirectory,
        apps,
        ..NOTHING
    }
}

const CLI_CASES: OracleScope = OracleScope::Tools(&["cli"]);

pub const ROWS: &[Row] = &[
    // The runtimes, their documentation included.
    Row {
        paths: &["rust/"],
        runtimes: &[Runtime::Rust],
        ..NOTHING
    },
    Row {
        paths: &["go/"],
        runtimes: &[Runtime::Go],
        ..NOTHING
    },
    // The Laravel and FastAPI apps read these two files of the Spring Boot target.
    consumers(
        &[
            "scripts/consumers/targets/spring-boot/credentials.json",
            "scripts/consumers/targets/spring-boot/contract-source.sh",
        ],
        &[Family::Fastapi, Family::Laravel, Family::Spring],
    ),
    // The overlays of an app are its target and the bases its `overlay.base` files name.
    consumers(
        &[
            "scripts/consumers/targets/hono/",
            "scripts/consumers/targets/server-types/",
        ],
        &[Family::Node, Family::React],
    ),
    consumers(
        &[
            "scripts/consumers/targets/react-tanstack/",
            "scripts/consumers/targets/react/",
            "scripts/consumers/targets/vite/",
            "scripts/consumers/targets/front/",
            "scripts/consumers/targets/front-queries/",
            "scripts/consumers/targets/fetch-client/",
        ],
        &[Family::React],
    ),
    consumers(
        &[
            "scripts/consumers/targets/laravel/",
            "scripts/consumers/php/",
        ],
        &[Family::Laravel],
    ),
    consumers(
        &[
            "scripts/consumers/targets/fastapi/",
            "scripts/consumers/python/",
        ],
        &[Family::Fastapi],
    ),
    consumers(
        &["scripts/consumers/targets/spring-boot/"],
        &[Family::Spring],
    ),
    consumers(&[CONSUMER_TARGETS], &[]),
    consumers(&["scripts/consumers/"], ALL_APPS),
    Row {
        paths: &[
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo/",
            ".github/",
            "xtask/",
            "scripts/",
            "examples/",
        ],
        ..EVERYTHING
    },
    // The inputs of the apps.
    fixtures(&["fixtures/reference/"], ALL_APPS),
    fixtures(
        &["fixtures/golden/pack-laravel/"],
        &[Family::Laravel, Family::Fastapi, Family::Spring],
    ),
    // The runtimes are tested on the shared vectors.
    Row {
        runtimes: &[Runtime::Rust, Runtime::Go],
        ..fixtures(&["fixtures/vectors/"], &[])
    },
    fixtures(&["fixtures/"], &[]),
    // Embedded in the binary.
    Row {
        paths: &["packages/core/spec/"],
        oracle: OracleScope::Everything,
        apps: CORE_APPS,
        vitest: VitestScope::Package,
        ..NOTHING
    },
    // Inert: the agent map, release notes, agent files, skills and documentation.
    apps_only(
        &[
            ".codebase-map/",
            ".changeset/",
            ".claude/",
            "skills/",
            "docs/",
            "*.md",
        ],
        &[],
    ),
    Row {
        tests: TestScope::Workspace,
        ..crates(
            &[
                "crates/js/",
                "crates/json/",
                "crates/span/",
                "crates/naming/",
                "crates/paths/",
                "crates/ir/",
                "crates/diagnostics/",
                "crates/target/",
                "crates/plan/",
            ],
            OracleScope::Everything,
            CORE_APPS,
        )
    },
    crates(
        &[
            "crates/authoring/",
            "crates/load/",
            "crates/validate/",
            "crates/finalize/",
            "crates/pipeline/",
            "crates/pass-access-identity/",
            "crates/pass-access-rights/",
            "crates/pass-derive-errors/",
            "crates/pass-derive-wire/",
            "crates/pass-link/",
            "crates/pass-tree-nodes/",
            "crates/pass-tree-schemas/",
            "crates/pass-tree-shared/",
            "crates/templates/",
            "crates/compiler/",
            "crates/ir-check/",
        ],
        OracleScope::Everything,
        &[Family::Node],
    ),
    crates(
        &["crates/openapi/"],
        OracleScope::Tools(&["openapi", "openapi-merge"]),
        &[],
    ),
    crates(&["crates/lint/"], OracleScope::Tools(&["lint"]), &[]),
    crates(&["crates/diff/"], OracleScope::Tools(&["diff"]), &[]),
    crates(
        &["crates/diff-table/"],
        OracleScope::Tools(&["diff-table"]),
        &[],
    ),
    crates(&["crates/bundle/"], OracleScope::Tools(&["bundle"]), &[]),
    crates(
        &["crates/bundle-fetch/"],
        OracleScope::Tools(&["bundle-fetch"]),
        &[],
    ),
    crates(
        &["crates/bundle-source/"],
        OracleScope::Tools(&["bundle", "bundle-fetch"]),
        &[],
    ),
    crates(
        &["crates/cli-config/"],
        OracleScope::Tools(&["cli-config"]),
        &[],
    ),
    crates(
        &["crates/editor-schemas/"],
        OracleScope::Tools(&["editor-schemas"]),
        &[],
    ),
    crates(&["crates/cli/"], CLI_CASES, &[]),
    crates(
        &[
            "crates/code-model/",
            "crates/family-php/",
            "crates/gen-laravel/",
            "crates/gen-symfony/",
            "crates/gen-api-platform/",
        ],
        CLI_CASES,
        &[Family::Laravel],
    ),
    crates(
        &[
            "crates/family-python/",
            "crates/family-django/",
            "crates/gen-fastapi/",
            "crates/gen-ninja/",
            "crates/gen-drf/",
        ],
        CLI_CASES,
        &[Family::Fastapi],
    ),
    crates(&["crates/gen-spring-boot/"], CLI_CASES, &[Family::Spring]),
    crates(&["crates/family-rust/"], CLI_CASES, &[]),
    apps_only(&["jvm/"], &[Family::Spring]),
    crates(
        &[
            "crates/family-typescript/",
            "crates/family-validators/",
            "crates/family-node-server/",
            "crates/gen-fastify/",
            "crates/gen-nestjs/",
            "crates/gen-adonis/",
            "crates/gen-zod/",
            "crates/gen-yup/",
            "crates/gen-class-validator/",
            "crates/gen-ts/",
            "crates/gen-nextjs/",
        ],
        CLI_CASES,
        &[Family::Node],
    ),
    crates(
        &[
            "crates/family-fetch-client/",
            "crates/family-front-queries/",
            "crates/gen-fetch/",
            "crates/gen-msw/",
            "crates/gen-react/",
            "crates/gen-vue/",
            "crates/gen-angular/",
        ],
        CLI_CASES,
        &[Family::React],
    ),
    crates(
        &[
            "crates/writer/",
            "crates/format/",
            "crates/generate/",
            "crates/generators/",
        ],
        CLI_CASES,
        &[Family::Node, Family::Laravel],
    ),
    // The harnesses: the oracle itself, the probe generator, and the suites the apps run.
    crates(&["crates/oracle/"], OracleScope::Everything, &[]),
    crates(&["crates/gen-probe/"], CLI_CASES, &[]),
    crates(&["crates/target-testing/"], OracleScope::Nothing, &[]),
    crates(
        &["crates/test-server/"],
        CLI_CASES,
        &[Family::Node, Family::Fastapi, Family::Laravel],
    ),
    crates(&["crates/test-client/"], CLI_CASES, &[Family::React]),
    crates(
        &["crates/test-harness/"],
        CLI_CASES,
        &[
            Family::Node,
            Family::React,
            Family::Fastapi,
            Family::Laravel,
        ],
    ),
    apps_only(&["php/", "python/"], &[Family::Laravel, Family::Fastapi]),
    package(&["packages/packs/pack-spring/"], &[Family::Spring]),
    package(&["packages/packs/"], &[Family::Node, Family::Laravel]),
    package(
        &[
            "packages/targets/codegen-angular/",
            "packages/targets/codegen-axios/",
            "packages/targets/codegen-fetch/",
            "packages/targets/codegen-msw/",
            "packages/targets/codegen-react/",
            "packages/targets/codegen-vue/",
        ],
        &[Family::React],
    ),
    package(&["packages/"], &[Family::Node]),
];

/// The row of `path`, `None` when no row matches it.
pub fn row_of(path: &str) -> Option<&'static Row> {
    ROWS.iter()
        .find(|row| row.paths.iter().any(|pattern| matches(pattern, path)))
}

fn matches(pattern: &str, path: &str) -> bool {
    if pattern.ends_with('/') {
        return path.starts_with(pattern);
    }

    match pattern.strip_prefix('*') {
        Some(extension) => path.ends_with(extension),
        None => path == pattern,
    }
}
