//! The commands of the CLI, in the order the usage text lists them, with their usage lines.

/// The argument that prints the version of the binary, given in place of a command.
pub(crate) const VERSION_ARGUMENT: &str = "--version";

/// The line of [`VERSION_ARGUMENT`] in the usage text, after the commands.
pub(crate) const VERSION_USAGE: &str =
    "  --version                                Print the version of seampact.";

/// One command of the CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Command {
    Init,
    Compile,
    Generate,
    Check,
    Lint,
    Diff,
    Explain,
    Bundle,
    Test,
    Layout,
}

impl Command {
    /// Every command, in the order of the usage text.
    pub(crate) const ALL: [Self; 10] = [
        Self::Init,
        Self::Compile,
        Self::Generate,
        Self::Check,
        Self::Lint,
        Self::Diff,
        Self::Explain,
        Self::Bundle,
        Self::Test,
        Self::Layout,
    ];

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|command| command.as_str() == name)
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Init => "init",
            Self::Compile => "compile",
            Self::Generate => "generate",
            Self::Check => "check",
            Self::Lint => "lint",
            Self::Diff => "diff",
            Self::Explain => "explain",
            Self::Bundle => "bundle",
            Self::Test => "test",
            Self::Layout => "layout",
        }
    }

    /// The command's lines of the usage text.
    pub(crate) const fn usage(self) -> &'static str {
        match self {
            Self::Init => {
                "  init [--blank] [--editor-schemas[=ignore|commit|none]] [--no-modelines] [--no-ignore-files]\n                                           Write a new project here: seampact.config.yaml and contract/api.yaml, a small example (--blank: the api header alone), with its modeline and editor schemas, git-ignored by default.\n  init --modelines [--config <path>] [--editor-schemas[=ignore|commit|none]] [--no-ignore-files]\n                                           Write or correct the modeline of every contract file of the app config's `path` sources, and their editor schemas."
            }
            Self::Compile => {
                "  compile [--config <path>] [--out <dir>] [--editor-schemas]\n                                           Compile the contract sources the app config's targets use; --editor-schemas writes each contract's editor schemas, which check declared names (to workspace.editorSchemas, .seampact/schemas by default)."
            }
            Self::Generate => {
                "  generate [--config <path>] [--force] [--app-directory <dir> [--config-name <label>]] [--bundle-directory <source>=<dir>] [--installed <coordinates>=<version>]\n                                           Generate every target entry of the app config, or of every app a root config lists; --force overwrites, or removes when stale, a generated file edited by hand. A build plugin passes --app-directory (the --config text read as that directory's app config, named --config-name in problems), --bundle-directory (a bundle it already fetched, checked against the source's integrity, never fetched) and --installed (once for each <group:artifact> of the compile classpath the Spring Boot entries are checked against, one left out being absent there; the Python command passes pypi:<name> for each installed distribution the Python entries are checked against)."
            }
            Self::Check => {
                "  check [--config <path>] [--app-directory <dir> [--config-name <label>]] [--bundle-directory <source>=<dir>] [--installed <coordinates>=<version>] [--build-directory <dir>]\n                                           Fail when the committed generated files or documents differ from a fresh run; --app-directory, --config-name, --bundle-directory and --installed as for generate. A build plugin passes --build-directory, its own output directory: generated files that do not exist under it are not compared."
            }
            Self::Lint => {
                "  lint [--config <path>]                   Run the core lint rules over each contract source."
            }
            Self::Diff => {
                "  diff --against <path> [--config <path>]  Classify the changes since the IRs at <path> (an IR file, or a directory of <api>.ir.json that \"compile --out <dir>\" writes)."
            }
            Self::Explain => {
                "  explain <api>.<operationId> [--config <path>]  Print one operation whole, each line commented with the derivation and the file and line it comes from; the api may be left out when the sources hold one."
            }
            Self::Bundle => {
                "  bundle (--out <dir> | --tarball <file> | --npm-package <dir>) [--source <name>] [--name <name>] [--version <version>] [--config <path>]\n                                           Write the bundle of a `path` source (the config's only one, or --source) and print its integrity; the contract name and version default to the workspace's package.json."
            }
            Self::Test => {
                "  test client --target <id> [--apis <list>] [--report <path>] -- <driver command>\n                                           Prove a generated client: serve the scripted cases on a local port, run the driver with SEAMPACT_CLIENT_URL set to that address, and fail on a case that does not pass; --apis names the apis the client was generated for (tasks,tasksService by default).\n  test server --target <id> [--base-url <url>] --profile <p>... [--apis <list>] [--contract <directory>] [--report-dir <dir>] [--expectations <file>] [-- <app command>]\n                                           Prove a running server: send it the server cases of each profile and fail on a case that does not pass; --apis names the apis it serves (every one by default). A pack:<name> profile needs --contract, the directory of the workspace.yaml the app serves, and --apis, the api that applies the pack first. --expectations names a JSON file of the app's own facts: refusals (case id to reason) and inputRulePointers (crossMember and unnamed). The command after `--` starts the app as the variant SEAMPACT_SUITE_BOOT_VARIANT names: once per case for --profile boot, run alone and without --base-url (it writes `seampact-suite: started` and exits 0, or refuses), and for an HTTP case that needs a variant (it writes `seampact-suite: serving <url>` and serves until stopped)."
            }
            Self::Layout => {
                "  layout [--config <path>] [--app-directory <dir> [--config-name <label>]]\n                                           Print, as one JSON object, where a run of one app reads and writes: its output directory, entries, sources and documents. Only the config is read; --app-directory and --config-name as for generate."
            }
        }
    }
}
