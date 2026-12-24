//! The two entries of the CLI: [`run_command`] dispatches one command line, [`run_cli`] prints a
//! bug as the binary does.

use std::ffi::OsString;

use camino::Utf8PathBuf;
use seampact_bundle::BundleNamedVersionOverride;
use seampact_cli_config::{
    CliIo, InstalledModules, print_problems, printable_field, unlocated_problem,
};
use seampact_generate::LocalBundles;
use seampact_paths::node_path;
use seampact_target::{GENERATOR_VERSION, Registry};
use seampact_test_harness::SuiteProfile;
use seampact_writer::HandEditPolicy;

use crate::bundle_command::{BundleCommandOptions, BundleOutputFlag, bundle_command};
use crate::check_command::{CheckOptions, check_command};
use crate::command::{Command, VERSION_ARGUMENT, VERSION_USAGE};
use crate::compile_command::{CompileOutputs, EditorSchemasMode, compile_command};
use crate::config_location::{ConfigLocation, command_config_location, config_location};
use crate::diff_command::diff_command;
use crate::explain_command::explain_command;
use crate::generate_command::{GenerateOptions, generate_command};
use crate::init_command::{EditorSchemasPolicy, InitOptions, InitWrite, init_command};
use crate::init_starter::StarterContent;
use crate::layout_command::layout_command;
use crate::lint_command::lint_command;
use crate::test_client_command::{TestClientOptions, test_client_command};
use crate::test_server_command::{
    AppCommandLine, PackContract, ServerRun, TestServerOptions, test_server_command,
};
use crate::{
    CliError, EXIT_REFUSED, EXIT_SUCCESS, EXIT_USAGE, OptionKind, OptionSpec, ParsedArgs,
    Positionals, parse_command_args,
};

/// The flags of the CLI design that are not available yet; each answers with exit code 2.
const WAITING_FLAGS: [&str; 3] = ["--watch", "--strict", "--source-map"];

const HELP_ARGUMENTS: [&str; 3] = ["help", "--help", "-h"];

/// Runs one command line, `argv` being the arguments after the program name, and answers the exit
/// code: 0 when everything was written, 1 on a refusal or a compile error, 2 on a usage error.
///
/// An argument that is not UTF-8 is read with replacement characters, as Node reads it.
///
/// # Errors
///
/// [`CliError::Internal`] on a bug, [`CliError::Io`] when the system refuses a file.
pub fn run_command(argv: &[OsString], io: &mut dyn CliIo) -> Result<i32, CliError> {
    run_command_with(argv, io, &seampact_generators::registry())
}

/// [`run_command`] with the generators of `registry`, as the oracle adds the probes.
pub(crate) fn run_command_with(
    argv: &[OsString],
    io: &mut dyn CliIo,
    registry: &Registry,
) -> Result<i32, CliError> {
    let arguments: Vec<String> = argv
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();

    let Some((command_name, rest)) = arguments.split_first() else {
        return Ok(usage_error(io, "No command given."));
    };

    if HELP_ARGUMENTS.contains(&command_name.as_str()) {
        io.stdout(&usage_text());

        return Ok(EXIT_SUCCESS);
    }

    if command_name == VERSION_ARGUMENT {
        return Ok(print_version(rest, io));
    }

    // What follows `--` on a `test` line belongs to the driver command, flags included.
    let is_test_line = command_name == Command::Test.as_str();
    let waiting_flag = rest
        .iter()
        .take_while(|argument| !(is_test_line && *argument == DRIVER_SEPARATOR))
        .find(|argument| {
            let flag_name = argument
                .split_once('=')
                .map_or(argument.as_str(), |(name, _)| name);

            WAITING_FLAGS.contains(&flag_name)
        });

    if let Some(waiting_flag) = waiting_flag {
        return Ok(not_available(io, &format!("The flag '{waiting_flag}'")));
    }

    let Some(command) = Command::from_name(command_name) else {
        return Ok(usage_error(
            io,
            &format!("Unknown command '{command_name}'."),
        ));
    };

    // Each command lane replaces its arm with the port of its `run<Command>` function.
    match command {
        Command::Init => run_init(rest, io),
        Command::Compile => run_compile(rest, io),
        Command::Generate => run_generate(rest, registry, io),
        Command::Check => run_check(rest, registry, io),
        Command::Lint => run_lint(rest, io),
        Command::Diff => run_diff(rest, io),
        Command::Explain => run_explain(rest, io),
        Command::Bundle => run_bundle(rest, io),
        Command::Test => run_test(rest, io),
        Command::Layout => run_layout(rest, io),
    }
}

fn print_version(rest: &[String], io: &mut dyn CliIo) -> i32 {
    if !rest.is_empty() {
        return usage_error(io, "`--version` takes no argument.");
    }

    io.stdout(&format!("{GENERATOR_VERSION}\n"));

    EXIT_SUCCESS
}

/// [`run_command`] as the binary runs it: an error prints its message and exits with 1, as an
/// uncaught error ends Node.
pub fn run_cli(argv: &[OsString], io: &mut dyn CliIo) -> i32 {
    match run_command(argv, io) {
        Ok(exit_code) => exit_code,
        Err(error) => {
            let message = error.to_string();
            let lines: Vec<String> = message.lines().map(printable_field).collect();

            io.stderr(&format!("{}\n", lines.join("\n")));

            EXIT_REFUSED
        }
    }
}

fn run_compile(args: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    let parsed = match parse_command_args(
        args,
        &[
            text_option("config"),
            text_option("out"),
            OptionSpec {
                name: "editor-schemas",
                kind: OptionKind::Flag,
            },
        ],
        Positionals::Refused,
    ) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };
    let outputs = CompileOutputs {
        ir_out_dir: parsed.text("out").map(str::to_owned),
        editor_schemas: if parsed.flag("editor-schemas") {
            EditorSchemasMode::Write
        } else {
            EditorSchemasMode::Skip
        },
    };

    compile_command(&config_location_of(&parsed, io), &outputs, io)
}

fn run_lint(args: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    let parsed = match parse_command_args(args, &[text_option("config")], Positionals::Refused) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };

    lint_command(&config_location_of(&parsed, io), io)
}

fn run_diff(args: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    let parsed = match parse_command_args(
        args,
        &[text_option("config"), text_option("against")],
        Positionals::Refused,
    ) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };

    let Some(against) = parsed.text("against") else {
        return Ok(usage_error(io, "`diff` needs `--against <path>`."));
    };

    diff_command(&config_location_of(&parsed, io), against, io)
}

/// A bare `--editor-schemas` asks for the default policy.
const EDITOR_SCHEMAS_FLAG: &str = "--editor-schemas";

fn run_init(args: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    let with_policy: Vec<String> = args
        .iter()
        .map(|argument| {
            if argument == EDITOR_SCHEMAS_FLAG {
                format!(
                    "{EDITOR_SCHEMAS_FLAG}={}",
                    EditorSchemasPolicy::Ignore.as_str()
                )
            } else {
                argument.clone()
            }
        })
        .collect();
    let parsed = match parse_command_args(
        &with_policy,
        &[
            text_option("config"),
            flag_option("blank"),
            flag_option("modelines"),
            text_option("editor-schemas"),
            flag_option("no-modelines"),
            flag_option("no-ignore-files"),
        ],
        Positionals::Refused,
    ) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };
    let policy = parsed
        .text("editor-schemas")
        .unwrap_or(EditorSchemasPolicy::Ignore.as_str());
    let Some(editor_schemas) = EditorSchemasPolicy::ALL
        .into_iter()
        .find(|each| each.as_str() == policy)
    else {
        let policies: Vec<&str> = EditorSchemasPolicy::ALL
            .into_iter()
            .map(EditorSchemasPolicy::as_str)
            .collect();

        return Ok(usage_error(
            io,
            &format!(
                "`--editor-schemas` takes {}, not '{policy}'.",
                policies.join(", ")
            ),
        ));
    };
    let ignore_files = if parsed.flag("no-ignore-files") {
        InitWrite::Skip
    } else {
        InitWrite::Write
    };

    if parsed.flag("modelines") {
        if parsed.flag("blank") || parsed.flag("no-modelines") {
            return Ok(usage_error(
                io,
                "`init --modelines` writes no new project: drop `--blank` and `--no-modelines`.",
            ));
        }

        return init_command(
            &InitOptions::Modelines {
                location: config_location_of(&parsed, io),
                editor_schemas,
                ignore_files,
            },
            io,
        );
    }

    if parsed.text("config").is_some() {
        return Ok(usage_error(
            io,
            "`init` writes its config in the working directory; `--config` goes with `--modelines`.",
        ));
    }

    init_command(
        &InitOptions::NewProject {
            content: if parsed.flag("blank") {
                StarterContent::Blank
            } else {
                StarterContent::Example
            },
            editor_schemas,
            modelines: if parsed.flag("no-modelines") {
                InitWrite::Skip
            } else {
                InitWrite::Write
            },
            ignore_files,
        },
        io,
    )
}

fn run_explain(args: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    let parsed = match parse_command_args(args, &[text_option("config")], Positionals::Allowed) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };

    let [operation] = parsed.positionals() else {
        return Ok(usage_error(
            io,
            "`explain` takes one operation, as `<api>.<operationId>`.",
        ));
    };

    explain_command(&config_location_of(&parsed, io), operation, io)
}

fn run_bundle(args: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    let parsed = match parse_command_args(
        args,
        &[
            text_option("config"),
            text_option("source"),
            text_option("out"),
            text_option("tarball"),
            text_option("npm-package"),
            text_option("name"),
            text_option("version"),
        ],
        Positionals::Refused,
    ) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };
    let given: Vec<_> = BundleOutputFlag::ALL
        .into_iter()
        .filter_map(|flag| parsed.text(flag.as_str()).map(|path| flag.output(path)))
        .collect();

    let [output] = given.as_slice() else {
        return Ok(usage_error(
            io,
            "`bundle` needs exactly one of `--out`, `--tarball` and `--npm-package`.",
        ));
    };
    let options = BundleCommandOptions {
        output: output.clone(),
        contract: BundleNamedVersionOverride {
            name: parsed.text("name").map(str::to_owned),
            version: parsed.text("version").map(str::to_owned),
        },
        source: parsed.text("source").map(str::to_owned),
    };

    bundle_command(&config_location_of(&parsed, io), &options, io)
}

fn run_test(args: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    match args.split_first() {
        Some((subcommand, rest)) if subcommand == "client" => run_test_client(rest, io),
        Some((subcommand, rest)) if subcommand == "server" => run_test_server(rest, io),
        _ => Ok(usage_error(
            io,
            "`test` takes a subcommand: `client` or `server`.",
        )),
    }
}

/// Ends the options of a `test` subcommand; the command it runs follows.
const DRIVER_SEPARATOR: &str = "--";

/// The arguments before `--`, and the command after it when the line has one.
fn split_at_driver_separator(arguments: &[String]) -> (&[String], Option<&[String]>) {
    let mut halves = arguments.splitn(2, |argument| argument == DRIVER_SEPARATOR);

    (halves.next().unwrap_or_default(), halves.next())
}

fn run_test_client(client_arguments: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    let (own_arguments, driver_command) = split_at_driver_separator(client_arguments);
    let parsed = match parse_command_args(
        own_arguments,
        &[
            text_option("target"),
            text_option("apis"),
            text_option("report"),
        ],
        Positionals::Refused,
    ) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };

    let Some(target) = parsed.text("target").filter(|target| !target.is_empty()) else {
        return Ok(usage_error(io, "`test client` needs `--target <id>`."));
    };

    let Some((driver_program, driver_arguments)) = driver_command.and_then(<[String]>::split_first)
    else {
        return Ok(usage_error(
            io,
            "`test client` needs the driver command after `--`.",
        ));
    };

    let apis: Vec<String> = parsed
        .text("apis")
        .map(|list| list.split(',').map(str::to_owned).collect())
        .unwrap_or_default();
    let options = TestClientOptions {
        target: target.to_owned(),
        apis,
        report_file: parsed
            .text("report")
            .map(|path| node_path::resolve(io.cwd(), path)),
        driver_program: driver_program.clone(),
        driver_arguments: driver_arguments.to_vec(),
    };

    test_client_command(&options, io)
}

/// The only scheme `--base-url` takes.
const BASE_URL_SCHEME: &str = "http://";

fn run_test_server(server_arguments: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    let (own_arguments, app_command) = split_at_driver_separator(server_arguments);
    let parsed = match parse_command_args(
        own_arguments,
        &[
            text_option("target"),
            text_option("base-url"),
            text_option("apis"),
            text_option("contract"),
            text_option("report-dir"),
            text_option("expectations"),
            OptionSpec {
                name: "profile",
                kind: OptionKind::TextList,
            },
        ],
        Positionals::Refused,
    ) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };

    match test_server_options(&parsed, app_command, io) {
        Ok(options) => test_server_command(&options, io),
        Err(message) => Ok(usage_error(io, &message)),
    }
}

/// The run `test server` asks for, or the usage message refusing its options.
fn test_server_options(
    parsed: &ParsedArgs,
    app_command: Option<&[String]>,
    io: &dyn CliIo,
) -> Result<TestServerOptions, String> {
    let target = required_server_option(parsed, "target")?;
    let profiles = parsed
        .texts("profile")
        .iter()
        .map(|text| match SuiteProfile::parse(text) {
            Some(
                profile @ (SuiteProfile::Default
                | SuiteProfile::HandWritten
                | SuiteProfile::Boot
                | SuiteProfile::Pack(_)),
            ) => Ok(profile),
            Some(profile) => Err(format!("The `{profile}` profile is not available yet.")),
            None => Err(format!("`--profile` names no profile: '{text}'.")),
        })
        .collect::<Result<Vec<_>, _>>()?;

    if profiles.is_empty() {
        return Err("`test server` needs `--profile`.".to_owned());
    }

    let app = app_command
        .map(|line| {
            line.split_first()
                .map(|(program, arguments)| AppCommandLine {
                    program: program.clone(),
                    arguments: arguments.to_vec(),
                })
                .ok_or_else(|| "`test server` needs the app command after `--`.".to_owned())
        })
        .transpose()?;
    let apis: Option<Vec<String>> = parsed
        .text("apis")
        .map(|list| list.split(',').map(str::to_owned).collect());
    let pack_contract = pack_contract_of(parsed, &profiles, apis.as_deref(), io)?;
    let server_run = if profiles.contains(&SuiteProfile::Boot) {
        boot_run(parsed, &profiles, app)?
    } else {
        http_run(parsed, profiles, app)?
    };

    Ok(TestServerOptions {
        target: target.to_owned(),
        server_run,
        apis,
        pack_contract,
        report_directory: parsed
            .text("report-dir")
            .map(|path| node_path::resolve(io.cwd(), path)),
        expectations: parsed
            .text("expectations")
            .map(|path| node_path::resolve(io.cwd(), path)),
    })
}

fn required_server_option<'parsed>(
    parsed: &'parsed ParsedArgs,
    name: &str,
) -> Result<&'parsed str, String> {
    parsed
        .text(name)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("`test server` needs `--{name}`."))
}

/// The HTTP profiles of a running server, or the usage message refusing `--base-url`.
fn http_run(
    parsed: &ParsedArgs,
    profiles: Vec<SuiteProfile>,
    variant_app: Option<AppCommandLine>,
) -> Result<ServerRun, String> {
    let base_url = required_server_option(parsed, "base-url")?;

    if !base_url.starts_with(BASE_URL_SCHEME) {
        return Err(format!(
            "`--base-url` takes an {BASE_URL_SCHEME} URL, not '{base_url}'; https is not available yet."
        ));
    }

    Ok(ServerRun::Http {
        base_url: base_url.to_owned(),
        profiles,
        variant_app,
    })
}

/// The `boot` run, or the usage message refusing what it would not read.
fn boot_run(
    parsed: &ParsedArgs,
    profiles: &[SuiteProfile],
    app: Option<AppCommandLine>,
) -> Result<ServerRun, String> {
    if profiles
        .iter()
        .any(|profile| *profile != SuiteProfile::Boot)
    {
        return Err("`--profile boot` runs alone: the command after `--` starts the app there, and a variant app in an HTTP profile.".to_owned());
    }

    for name in ["base-url", "apis"] {
        if parsed.text(name).is_some() {
            return Err(format!("`--{name}` is not read by the `boot` profile."));
        }
    }

    app.map(ServerRun::Boot).ok_or_else(|| {
        "The `boot` profile needs the command that starts the app, after `--`.".to_owned()
    })
}

/// The contract a pack profile reads, or the usage message refusing `--contract` and `--apis`.
fn pack_contract_of(
    parsed: &ParsedArgs,
    profiles: &[SuiteProfile],
    apis: Option<&[String]>,
    io: &dyn CliIo,
) -> Result<Option<PackContract>, String> {
    let pack_profile = profiles
        .iter()
        .find(|profile| matches!(profile, SuiteProfile::Pack(_)));
    let directory = parsed.text("contract").filter(|path| !path.is_empty());
    let Some(profile) = pack_profile else {
        return match parsed.text("contract") {
            Some(_) => Err("`--contract` is read by a `pack:<name>` profile only.".to_owned()),
            None => Ok(None),
        };
    };
    let Some(directory) = directory else {
        return Err(format!("The `{profile}` profile needs `--contract`."));
    };
    let Some(apis) = apis else {
        return Err(format!(
            "The `{profile}` profile needs `--apis`, the api that applies the pack first."
        ));
    };

    Ok(Some(PackContract {
        directory: node_path::resolve(io.cwd(), directory),
        apis: apis.to_vec(),
    }))
}

/// The options that say where the config of a plugin run is.
const PLUGIN_CONFIG_OPTIONS: [OptionSpec; 3] = [
    text_option("config"),
    text_option("app-directory"),
    text_option("config-name"),
];

/// The options `generate` and `check` share beside those of the config.
const PLUGIN_RUN_OPTIONS: [OptionSpec; 2] = [
    OptionSpec {
        name: "bundle-directory",
        kind: OptionKind::TextList,
    },
    OptionSpec {
        name: "installed",
        kind: OptionKind::TextList,
    },
];

/// What `generate`, `check` and `layout` run on: the app config, the file its text is read from when a
/// host hands it over (`--app-directory`), and what a build plugin already resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginRun {
    /// The app config and its display name.
    pub(crate) location: ConfigLocation,
    /// The file the app config's text is read from, when it is not `location.file`.
    pub(crate) text_file: Option<Utf8PathBuf>,
    /// The bundle directory of each source, `--bundle-directory <source>=<dir>`.
    pub(crate) local_bundles: LocalBundles,
    /// What is installed, `--installed <coordinates>=<version>`: the modules of the compile
    /// classpath, or `pypi:` distributions; `layout` takes none.
    pub(crate) installed_modules: Option<InstalledModules>,
}

fn run_generate(args: &[String], registry: &Registry, io: &mut dyn CliIo) -> Result<i32, CliError> {
    let options = [
        PLUGIN_CONFIG_OPTIONS.as_slice(),
        &PLUGIN_RUN_OPTIONS,
        &[flag_option("force")],
    ]
    .concat();
    let parsed = match parse_command_args(args, &options, Positionals::Refused) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };
    let run = match plugin_run_of(&parsed, io) {
        Ok(run) => run,
        Err(message) => return Ok(usage_error(io, &message)),
    };
    let on_hand_edit = if parsed.flag("force") {
        HandEditPolicy::Overwrite
    } else {
        HandEditPolicy::Refuse
    };

    generate_command(&run, registry, io, GenerateOptions { on_hand_edit })
}

const BUILD_DIRECTORY_OPTION: &str = "build-directory";

fn run_check(args: &[String], registry: &Registry, io: &mut dyn CliIo) -> Result<i32, CliError> {
    let options = [
        PLUGIN_CONFIG_OPTIONS.as_slice(),
        &PLUGIN_RUN_OPTIONS,
        &[text_option(BUILD_DIRECTORY_OPTION)],
    ]
    .concat();
    let parsed = match parse_command_args(args, &options, Positionals::Refused) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };
    let run = match plugin_run_of(&parsed, io) {
        Ok(run) => run,
        Err(message) => return Ok(usage_error(io, &message)),
    };

    // An empty value would resolve to the working directory and skip the whole project.
    if parsed.text(BUILD_DIRECTORY_OPTION) == Some("") {
        return Ok(usage_error(
            io,
            "`--build-directory` takes a directory, not an empty value.",
        ));
    }

    let options = CheckOptions {
        build_directory: parsed
            .text(BUILD_DIRECTORY_OPTION)
            .map(|directory| node_path::resolve(io.cwd(), directory)),
    };

    check_command(&run, registry, io, &options)
}

fn run_layout(args: &[String], io: &mut dyn CliIo) -> Result<i32, CliError> {
    let parsed = match parse_command_args(args, &PLUGIN_CONFIG_OPTIONS, Positionals::Refused) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(usage_error(io, error.message())),
    };
    let run = match plugin_run_of(&parsed, io) {
        Ok(run) => run,
        Err(message) => return Ok(usage_error(io, &message)),
    };

    layout_command(&run, io)
}

/// The run `generate`, `check` or `layout` reads, or the usage message refusing its flags.
fn plugin_run_of(parsed: &ParsedArgs, io: &dyn CliIo) -> Result<PluginRun, String> {
    let config = parsed.text("config");
    let app_directory = parsed.text("app-directory");
    let config_name = parsed.text("config-name");
    let installed_modules =
        InstalledModules::parse(parsed.texts("installed")).map_err(|error| error.to_string())?;
    let mut local_bundles = LocalBundles::new();

    for pair in parsed.texts("bundle-directory") {
        let (source, directory) = match pair.split_once('=') {
            Some((source, directory)) if !source.is_empty() && !directory.is_empty() => {
                (source, directory)
            }
            _ => {
                return Err(format!(
                    "`--bundle-directory` takes <source>=<dir>, not '{pair}'."
                ));
            }
        };

        if local_bundles.contains_key(source) {
            return Err(format!(
                "`--bundle-directory` hands over the source '{source}' twice; pass one directory per source."
            ));
        }

        local_bundles.insert(source.to_owned(), node_path::resolve(io.cwd(), directory));
    }

    if config_name.is_some_and(|name| {
        name.chars().all(seampact_js::is_ecmascript_white_space) || name.contains(['\r', '\n'])
    }) {
        return Err(
            "`--config-name` takes a non-empty, one-line label, the name problems give the config."
                .to_owned(),
        );
    }

    let Some(app_directory) = app_directory else {
        if config_name.is_some() {
            return Err(
                "`--config-name` names the config `--app-directory` reads; pass both.".to_owned(),
            );
        }

        return Ok(PluginRun {
            location: command_config_location(io.cwd(), config),
            text_file: None,
            local_bundles,
            installed_modules,
        });
    };

    let Some(config) = config else {
        return Err("`--app-directory` needs `--config <path>`, the file it reads.".to_owned());
    };
    let location = config_location(&node_path::resolve(io.cwd(), app_directory), None);

    if location.file.exists() {
        return Err(format!(
            "`--app-directory` reads --config as the app config of {}, which exists; pass that file with `--config` instead.",
            location.file
        ));
    }

    Ok(PluginRun {
        location: ConfigLocation {
            display_name: config_name.map_or(location.display_name, str::to_owned),
            file: location.file,
        },
        text_file: Some(node_path::resolve(io.cwd(), config)),
        local_bundles,
        installed_modules,
    })
}

const fn flag_option(name: &'static str) -> OptionSpec {
    OptionSpec {
        name,
        kind: OptionKind::Flag,
    }
}

const fn text_option(name: &'static str) -> OptionSpec {
    OptionSpec {
        name,
        kind: OptionKind::Text,
    }
}

fn config_location_of(
    parsed: &ParsedArgs,
    io: &dyn CliIo,
) -> crate::config_location::ConfigLocation {
    command_config_location(io.cwd(), parsed.text("config"))
}

/// Prints a `cli.usage` problem and the usage text, and answers the usage exit code.
pub(crate) fn usage_error(io: &mut dyn CliIo, message: &str) -> i32 {
    let problem = unlocated_problem(
        "cli.usage",
        message.to_owned(),
        "Run `seampact help` for the commands and their options.",
    );

    print_problems(io, &[problem]);
    io.stderr(&usage_text());

    EXIT_USAGE
}

fn not_available(io: &mut dyn CliIo, subject: &str) -> i32 {
    let problem = unlocated_problem(
        "cli.not-available",
        format!("{subject} is not available yet."),
        &format!("Use {}.", listed(&quoted_commands())),
    );

    print_problems(io, &[problem]);

    EXIT_USAGE
}

fn usage_text() -> String {
    let lines: Vec<&str> = Command::ALL.iter().map(|command| command.usage()).collect();

    format!(
        "Usage: seampact <command> [options]\n\nCommands:\n{}\n{VERSION_USAGE}\n",
        lines.join("\n")
    )
}

/// `seampact compile`, then the other names, each in backticks.
fn quoted_commands() -> Vec<String> {
    Command::ALL
        .iter()
        .map(|command| match command {
            Command::Compile => "`seampact compile`".to_owned(),
            other => format!("`{}`", other.as_str()),
        })
        .collect()
}

/// `a`, `b` or `c`.
fn listed(names: &[String]) -> String {
    match names.split_last() {
        Some((last, leading)) if !leading.is_empty() => format!("{} or {last}", leading.join(", ")),
        _ => names.concat(),
    }
}
