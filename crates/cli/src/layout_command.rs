//! `seampact layout`: prints where a run of one app reads and writes, for the build plugins that
//! declare it as their inputs and outputs.

use std::collections::BTreeSet;

use seampact_bundle_source::BundleSourceForm;
use seampact_cli_config::{
    ApiPlacements, CliIo, DocumentPlacement, LoadedAppConfig, Problems, ReadRunConfigOutcome,
    ResolvedSource, RunConfig, default_document_directory, open_api_api_names, read_run_config,
    unlocated_problem,
};
use seampact_diagnostics::InternalError;
use seampact_generate::used_sources;
use seampact_writer::MANIFEST_FILE_NAME;
use serde::Serialize;

use crate::run_cli::PluginRun;
use crate::stop::Stop;
use crate::{CliError, EXIT_SUCCESS, refuse};

/// The format of the printed layout; a plugin refuses one it does not know.
const LAYOUT_FORMAT: &str = "seampact-layout/1";

/// What a run of one app reads and writes, every path absolute.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppLayout<'config> {
    format: &'static str,
    out_dir: &'config str,
    /// False only when the config refuses local sources.
    allow_local: bool,
    entries: Vec<EntryLayout<'config>>,
    sources: Vec<SourceLayout<'config>>,
    documents: DocumentsLayout,
}

/// A target entry and the directory its files are written to.
#[derive(Debug, Serialize)]
struct EntryLayout<'config> {
    id: &'config str,
    #[serde(rename = "use")]
    use_name: &'config str,
    root: &'config str,
}

/// A source the run reads: a `path` directory, a `maven` artefact the build resolves, or neither
/// for a bundle the binary fetches itself.
#[derive(Debug, Serialize)]
struct SourceLayout<'config> {
    name: &'config str,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<&'config str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    maven: Option<&'config str>,
}

/// Where the documents go: the listed files with the manifest of each directory, or the default
/// directory, whose file names only the compiled contract gives.
#[derive(Debug, Default, Serialize)]
struct DocumentsLayout {
    files: BTreeSet<String>,
    directories: Vec<String>,
}

/// Reads the config of `run` and prints its layout as one line of JSON; no source is compiled or
/// fetched, and nothing is written.
///
/// # Errors
///
/// [`CliError`] when a file cannot be read, or for a bug.
pub(crate) fn layout_command(run: &PluginRun, io: &mut dyn CliIo) -> Result<i32, CliError> {
    let config = match read_one_app(run) {
        Ok(config) => config,
        Err(Stop::Refused(problems)) => return Ok(refuse(io, problems.as_slice())),
        Err(Stop::Failed(failure)) => return Err(failure),
    };
    let source_names = match used_sources(&config, &open_api_api_names(&config)) {
        Ok(names) => names,
        Err(problems) => return Ok(refuse(io, problems.as_slice())),
    };
    let layout = serde_json::to_string(&layout_of(&config, &source_names))
        .map_err(|error| InternalError::new(format!("the layout does not serialize: {error}")))?;

    io.stdout(&format!("{layout}\n"));

    Ok(EXIT_SUCCESS)
}

fn read_one_app(run: &PluginRun) -> Result<Box<LoadedAppConfig>, Stop> {
    let location = &run.location;

    match read_run_config(
        &location.file,
        &location.display_name,
        run.text_file.as_deref(),
    )? {
        ReadRunConfigOutcome::Refused(problems) => Err(Problems::new(problems).into()),
        ReadRunConfigOutcome::Read(RunConfig::App(config)) => Ok(config),
        ReadRunConfigOutcome::Read(RunConfig::Root(_)) => {
            let problem = unlocated_problem(
                "cli.layout.root",
                format!(
                    "{} is a monorepo root config, and `layout` prints the layout of one app.",
                    location.display_name
                ),
                "Pass the config of one of its apps with `--config`.",
            );

            Err(Problems::new(vec![problem]).into())
        }
    }
}

fn layout_of<'config>(
    config: &'config LoadedAppConfig,
    source_names: &[String],
) -> AppLayout<'config> {
    let entries = config
        .entries
        .iter()
        .map(|entry| EntryLayout {
            id: &entry.settings.id,
            use_name: &entry.settings.use_name,
            root: entry.root.as_str(),
        })
        .collect();
    let sources = config
        .sources
        .iter()
        .filter(|(name, _)| source_names.contains(name))
        .map(|(name, source)| source_layout(name, source))
        .collect();

    AppLayout {
        format: LAYOUT_FORMAT,
        out_dir: config.out_dir.as_str(),
        allow_local: config.allow_local != Some(false),
        entries,
        sources,
        documents: documents_layout(config),
    }
}

fn source_layout<'config>(
    name: &'config str,
    source: &'config ResolvedSource,
) -> SourceLayout<'config> {
    let (path, maven) = match source {
        ResolvedSource::Path { directory } => (Some(directory.as_str()), None),
        ResolvedSource::Bundle(bundle) => match &bundle.form {
            BundleSourceForm::Maven(coordinates) => (None, Some(coordinates.as_str())),
            BundleSourceForm::Package(_)
            | BundleSourceForm::Release(_)
            | BundleSourceForm::Git(_) => (None, None),
        },
    };

    SourceLayout { name, path, maven }
}

fn documents_layout(config: &LoadedAppConfig) -> DocumentsLayout {
    let Some(openapi) = &config.openapi else {
        return DocumentsLayout {
            files: BTreeSet::new(),
            directories: vec![default_document_directory(config).into_string()],
        };
    };
    let files = openapi
        .apis
        .values()
        .flat_map(placements_of)
        .flat_map(|placement| {
            [
                placement.file.to_string(),
                placement
                    .file
                    .with_file_name(MANIFEST_FILE_NAME)
                    .into_string(),
            ]
        })
        .collect();

    DocumentsLayout {
        files,
        directories: Vec::new(),
    }
}

fn placements_of(placements: &ApiPlacements) -> Vec<&DocumentPlacement> {
    match placements {
        ApiPlacements::One(placement) => vec![placement],
        ApiPlacements::ByDocument(by_document) => by_document.values().collect(),
    }
}
