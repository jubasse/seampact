//! The check of an app's entries against the compatibility matrix: the installed framework and
//! library versions each target was tested on.

use camino::Utf8Path;
use seampact_diagnostics::InternalError;
use seampact_json::{object_of, text_of};
use seampact_target::{
    CompatibilityKey, CompatibilityMatrix, FrameworkSupport, Generator, LibrarySupport,
    TargetCompatibility,
};

use crate::artefact_switches::select_artefacts;
use crate::check_level::MatrixCheckLevel;
use crate::go_compatibility::check_go_entries;
use crate::installed_modules::InstalledModules;
use crate::installed_version::{
    FRAMEWORK_MISSING_CODE, InstalledPackageRole, InstalledVersion, InstalledVersionOutcome,
    major_minor_of, read_installed_version,
};
use crate::package_manager::{DependencyKind, install_fix};
use crate::php_compatibility::{check_php_entries, php_support};
use crate::python_compatibility::{check_python_entries, python_support};
use crate::spring_compatibility::{check_spring_entries, spring_boot_support};
use crate::target_entry_settings::{ConfiguredTargetEntry, TargetEntrySettings};
use crate::{CliConfigError, CliProblem, entry_where, located_problem};

/// The artefact whose own validators import their library, as `OWN_VALIDATORS_ARTEFACT` of the
/// node-server boundary files.
const OWN_VALIDATORS_ARTEFACT: &str = "validators";

/// What the check finds: problems at the `error` level of `checks.matrix`, warnings otherwise.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CompatibilityOutcome {
    /// What fails the run.
    pub problems: Vec<CliProblem>,
    /// What the run reports and goes on.
    pub warnings: Vec<CliProblem>,
}

/// The minor of an installed framework, which only a framework with a floor is checked by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstalledMinor {
    /// The minor read with the major.
    Known(u64),
    /// The ecosystem records no floor, so the minor is not read.
    Unchecked,
}

/// A target entry with the generator its `use` names.
#[derive(Debug, Clone, Copy)]
pub struct EntryTarget<'config> {
    /// The entry and its output directory.
    pub entry: &'config ConfiguredTargetEntry,
    /// The generator the entry's `use` names.
    pub target: &'static dyn Generator,
}

/// The versions installed for one entry: its framework and each library its artefacts import.
#[derive(Debug, Clone, PartialEq)]
pub struct InstalledVersions {
    /// The framework package of the entry's target.
    pub framework: InstalledVersion,
    /// The libraries the entry's switched-on artefacts import.
    pub libraries: Vec<InstalledVersion>,
}

/// One entry as `check_compatibility` reads it.
#[derive(Debug)]
pub struct CompatibilityEntry<'input> {
    /// The entry's members.
    pub settings: &'input TargetEntrySettings,
    /// The generator the entry's `use` names.
    pub target: &'input dyn Generator,
    /// The versions installed; absent for a target the matrix records no framework for.
    pub installed: Option<InstalledVersions>,
}

/// What `check_compatibility` reads: the entries with their installed versions.
#[derive(Debug)]
pub struct CompatibilityInput<'input> {
    /// The target entries, in order.
    pub entries: &'input [CompatibilityEntry<'input>],
    /// The compatibility data.
    pub matrix: &'input CompatibilityMatrix,
    /// How an untested major is reported.
    pub level: MatrixCheckLevel,
}

/// What one item of a tested list is, as the messages name it: the majors of a framework or a
/// library, or the versions of a Python framework, some of which are tested by minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TestedUnit {
    /// Majors.
    Major,
    /// Majors or minors, by the framework.
    Version,
}

impl TestedUnit {
    const fn noun(self) -> &'static str {
        match self {
            Self::Major => "major",
            Self::Version => "version",
        }
    }

    const fn placeholder(self) -> &'static str {
        match self {
            Self::Major => "<major>",
            Self::Version => "<version>",
        }
    }
}

/// What a framework or a library is tested on.
pub(crate) struct TestedSubject<'subject> {
    /// The framework or library id.
    pub(crate) id: &'subject str,
    /// The units it is tested on.
    pub(crate) tested: &'subject [String],
    /// What one of them is.
    pub(crate) unit: TestedUnit,
}

/// Reads each entry's installed framework version from its output directory, where the generated
/// code resolves its imports, then checks the entries against `matrix`; a Spring Boot and a Python
/// entry are checked against `installed_modules`, which only the build tool and the Python launcher
/// know, and a PHP entry against what Composer installed.
///
/// # Errors
///
/// [`CliConfigError::Io`] when a `package.json` cannot be read, [`CliConfigError::Internal`] for a
/// bug.
pub fn check_app_compatibility(
    targets: &[EntryTarget<'_>],
    installed_modules: Option<&InstalledModules>,
    level: MatrixCheckLevel,
    matrix: &CompatibilityMatrix,
) -> Result<CompatibilityOutcome, CliConfigError> {
    let mut outcome = check_spring_entries(targets, installed_modules, level, matrix);
    let php = check_php_entries(targets, level, matrix);
    let python = check_python_entries(targets, installed_modules, level, matrix)?;

    for native in [php, python] {
        outcome.problems.extend(native.problems);
        outcome.warnings.extend(native.warnings);
    }

    outcome.problems.extend(check_go_entries(targets));

    let mut entries = Vec::with_capacity(targets.len());
    let mut problems = Vec::new();

    for each in targets {
        if spring_boot_support(each.target, matrix).is_some()
            || php_support(each.target, matrix).is_some()
            || python_support(each.target, matrix).is_some()
        {
            continue;
        }

        let entry = &each.entry.settings;
        let installed = match matrix_record_of(each.target, matrix) {
            Some(record) => read_installed_versions(each, record, &mut problems)?,
            None => None,
        };

        entries.push(CompatibilityEntry {
            settings: entry,
            target: each.target,
            installed,
        });
    }

    if !problems.is_empty() {
        outcome.problems.extend(problems);

        return Ok(outcome);
    }

    let checked = check_compatibility(&CompatibilityInput {
        entries: &entries,
        matrix,
        level,
    })?;

    outcome.problems.extend(checked.problems);
    outcome.warnings.extend(checked.warnings);

    Ok(outcome)
}

/// The versions installed for `each`, whose target the matrix records as `record`; the problems
/// of what is missing go to `problems`.
fn read_installed_versions(
    each: &EntryTarget<'_>,
    record: &TargetCompatibility,
    problems: &mut Vec<CliProblem>,
) -> Result<Option<InstalledVersions>, CliConfigError> {
    let entry = &each.entry.settings;
    let root = &each.entry.root;
    let where_ = entry_where(&entry.id, None);
    let framework = match read_installed_version(
        root,
        &record.framework.package,
        InstalledPackageRole::Framework,
        &where_,
    )? {
        InstalledVersionOutcome::Refused(problem) => {
            problems.push(problem);

            None
        }
        InstalledVersionOutcome::Installed(installed) => Some(installed),
    };
    let mut libraries = Vec::new();

    for library in libraries_in_use(entry, each.target, record) {
        match read_installed_version(
            root,
            &library.package,
            InstalledPackageRole::Library,
            &where_,
        )? {
            InstalledVersionOutcome::Refused(problem) => problems.push(problem),
            InstalledVersionOutcome::Installed(installed) => libraries.push(installed),
        }
    }

    problems.extend(own_validators_library_problems(
        entry,
        record,
        each.target,
        root,
    )?);

    Ok(framework.map(|framework| InstalledVersions {
        framework,
        libraries,
    }))
}

/// Checks each entry's installed framework and library versions against the matrix.
///
/// # Errors
///
/// [`InternalError`] when an entry the matrix records has no installed version or no library
/// record for an installed library.
pub fn check_compatibility(
    input: &CompatibilityInput<'_>,
) -> Result<CompatibilityOutcome, InternalError> {
    let mut outcome = CompatibilityOutcome::default();

    for each in input.entries {
        let entry = each.settings;
        let Some(record) = matrix_record_of(each.target, input.matrix) else {
            outcome.problems.extend(unrecorded_target_problems(entry));

            continue;
        };
        let installed = each.installed.as_ref().ok_or_else(|| {
            InternalError::new(format!(
                "no installed version of {} for the entry {}",
                record.framework.package, entry.id
            ))
        })?;

        check_entry(
            entry,
            record,
            &installed.framework,
            input.level,
            &mut outcome,
        );

        for library in &installed.libraries {
            check_library(entry, record, library, input.level, &mut outcome)?;
        }
    }

    Ok(outcome)
}

fn check_entry(
    entry: &TargetEntrySettings,
    record: &TargetCompatibility,
    installed: &InstalledVersion,
    level: MatrixCheckLevel,
    outcome: &mut CompatibilityOutcome,
) {
    let framework = &record.framework;
    let libraries = record.libraries.as_deref().unwrap_or_default();

    check_allow_untested(entry, framework, libraries, outcome);
    check_framework_version(
        entry,
        framework,
        installed,
        InstalledMinor::Unchecked,
        level,
        outcome,
    );
}

/// Checks the `allowUntested` items of `entry` against the framework and libraries of its target.
pub(crate) fn check_allow_untested(
    entry: &TargetEntrySettings,
    framework: &FrameworkSupport,
    libraries: &[LibrarySupport],
    outcome: &mut CompatibilityOutcome,
) {
    let allowed = &entry.allow_untested;

    let framework_items = tested_majors_of(framework)
        .into_iter()
        .map(|major| format!("{}@{major}", framework.id));
    let library_items = libraries.iter().flat_map(|library| {
        library
            .tested_majors
            .iter()
            .map(|major| format!("{}@{major}", library.id))
    });
    let tested_items: Vec<String> = framework_items.chain(library_items).collect();

    outcome.problems.extend(foreign_framework_problems(
        entry,
        &known_ids(framework, libraries),
        &framework.id,
        TestedUnit::Major,
        allowed,
    ));
    outcome.warnings.extend(allowed_tested_warnings(
        entry,
        &tested_items,
        TestedUnit::Major,
        allowed,
    ));
}

/// Checks the installed version of the framework `entry` generates for against its tested majors.
pub(crate) fn check_framework_version(
    entry: &TargetEntrySettings,
    framework: &FrameworkSupport,
    installed: &InstalledVersion,
    minor: InstalledMinor,
    level: MatrixCheckLevel,
    outcome: &mut CompatibilityOutcome,
) {
    let incompatible = framework
        .incompatible
        .iter()
        .find(|each| u64::from(each.major) == installed.major);

    if let Some(incompatible) = incompatible {
        outcome.problems.push(located_problem(
            "config.matrix.incompatible",
            format!(
                "{} {} is installed, and the target '{}' does not work on {} {}: {}",
                framework.package,
                installed.version,
                entry.use_name,
                framework.id,
                installed.major,
                incompatible.reason
            ),
            &format!(
                "Install a major of {} the target is tested on: {}.",
                framework.package,
                majors_text_of(framework)
            ),
            entry_where(&entry.id, None),
        ));

        return;
    }

    if let Some(floor) = &framework.floor
        && is_below_floor(installed.major, minor, floor)
    {
        outcome.problems.push(below_floor_problem(
            entry,
            &framework.id,
            &framework.package,
            &installed.version,
            floor,
            &majors_text_of(framework),
        ));

        return;
    }

    let tested = tested_texts(&tested_majors_of(framework));

    report_untested_major(
        entry,
        &TestedSubject {
            id: &framework.id,
            tested: &tested,
            unit: TestedUnit::Major,
        },
        installed,
        level,
        outcome,
    );
}

/// The refusal of the installed `version` of `package`, below the floor of the framework
/// `framework_id`; `tested_versions` lists those the target is tested on.
pub(crate) fn below_floor_problem(
    entry: &TargetEntrySettings,
    framework_id: &str,
    package: &str,
    version: &str,
    floor: &str,
    tested_versions: &str,
) -> CliProblem {
    located_problem(
        "config.matrix.incompatible",
        format!(
            "{package} {version} is installed, and the target '{}' works on {framework_id} {floor} or later only.",
            entry.use_name
        ),
        &format!("Install {package} {floor} or later (tested versions: {tested_versions})."),
        entry_where(&entry.id, None),
    )
}

/// Whether `major`.`minor` is below the `<major>.<minor>` floor, which the matrix load checked.
pub(crate) fn is_below_floor(major: u64, minor: InstalledMinor, floor: &str) -> bool {
    let InstalledMinor::Known(minor) = minor else {
        return false;
    };

    major_minor_of(floor).is_some_and(|floor| (major, minor) < floor)
}

fn check_library(
    entry: &TargetEntrySettings,
    record: &TargetCompatibility,
    installed: &InstalledVersion,
    level: MatrixCheckLevel,
    outcome: &mut CompatibilityOutcome,
) -> Result<(), InternalError> {
    let library = record
        .libraries
        .iter()
        .flatten()
        .find(|each| each.package == installed.package_name)
        .ok_or_else(|| {
            InternalError::new(format!(
                "no library record {} for the entry {}",
                installed.package_name, entry.id
            ))
        })?;

    report_untested_major(
        entry,
        &TestedSubject {
            id: &library.id,
            tested: &tested_texts(&library.tested_majors),
            unit: TestedUnit::Major,
        },
        installed,
        level,
        outcome,
    );

    Ok(())
}

/// The `allowUntested` item that accepts `installed`: its major, or its minor for a 0.x version.
fn allow_untested_item_of(framework_id: &str, installed: &InstalledVersion) -> String {
    if installed.major != 0 {
        return format!("{framework_id}@{}", installed.major);
    }

    let minor: String = installed
        .version
        .split('.')
        .nth(1)
        .unwrap_or_default()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();

    if minor.is_empty() {
        return format!("{framework_id}@0.<minor>");
    }

    format!("{framework_id}@0.{minor}")
}

fn tested_on_of(subject: &TestedSubject<'_>) -> String {
    if subject.tested.is_empty() {
        return format!("tested on no {} {} yet", subject.id, subject.unit.noun());
    }

    format!(
        "tested on {} {} only",
        subject.id,
        subject.tested.join(", ")
    )
}

fn tested_texts(majors: &[u32]) -> Vec<String> {
    majors.iter().map(u32::to_string).collect()
}

fn report_untested_major(
    entry: &TargetEntrySettings,
    subject: &TestedSubject<'_>,
    installed: &InstalledVersion,
    level: MatrixCheckLevel,
    outcome: &mut CompatibilityOutcome,
) {
    let allow_item = allow_untested_item_of(subject.id, installed);
    let major = installed.major.to_string();

    if subject.tested.contains(&major) || entry.allow_untested.contains(&allow_item) {
        return;
    }

    let problem = untested_problem(
        entry,
        subject,
        &installed.package_name,
        &installed.version,
        &allow_item,
    );

    report_at_level(problem, level, outcome);
}

/// The problem of the installed `version` of `package`, which nothing tested or `allow_item`
/// accepts yet.
pub(crate) fn untested_problem(
    entry: &TargetEntrySettings,
    subject: &TestedSubject<'_>,
    package: &str,
    version: &str,
    allow_item: &str,
) -> CliProblem {
    located_problem(
        "config.matrix.untested",
        format!(
            "{package} {version} is installed, and the target '{}' is {}.",
            entry.use_name,
            tested_on_of(subject)
        ),
        &format!(
            "Install a tested {}, or accept this one with `allowUntested: [{allow_item}]` on the entry.",
            subject.unit.noun()
        ),
        entry_where(&entry.id, None),
    )
}

/// Adds an untested version's `problem` as `checks.matrix` says.
pub(crate) fn report_at_level(
    problem: CliProblem,
    level: MatrixCheckLevel,
    outcome: &mut CompatibilityOutcome,
) {
    match level {
        MatrixCheckLevel::Error => outcome.problems.push(problem),
        MatrixCheckLevel::Warning => outcome.warnings.push(problem),
    }
}

/// The refusals of the `allowUntested` items that name none of `known_framework_ids`.
pub(crate) fn foreign_framework_problems(
    entry: &TargetEntrySettings,
    known_framework_ids: &[&str],
    framework_id: &str,
    unit: TestedUnit,
    allowed: &[String],
) -> Vec<CliProblem> {
    allowed
        .iter()
        .filter(|item| !known_framework_ids.contains(&framework_id_of(item)))
        .map(|item| {
            located_problem(
                "config.matrix.unknown-framework",
                format!(
                    "The `allowUntested` item '{item}' names the framework '{}', and the target '{}' serves '{framework_id}'.",
                    framework_id_of(item),
                    entry.use_name
                ),
                &format!("Write the item as '{framework_id}@{}', or remove it.", unit.placeholder()),
                entry_where(&entry.id, None),
            )
        })
        .collect()
}

/// The warnings of the `allowUntested` items among `tested_items`, which accept nothing.
pub(crate) fn allowed_tested_warnings(
    entry: &TargetEntrySettings,
    tested_items: &[String],
    unit: TestedUnit,
    allowed: &[String],
) -> Vec<CliProblem> {
    allowed
        .iter()
        .filter(|item| tested_items.contains(item))
        .map(|item| {
            located_problem(
                "config.matrix.allowed-tested",
                format!(
                    "The `allowUntested` item '{item}' names a {} the compatibility matrix tests the target '{}' on, so it accepts nothing.",
                    unit.noun(),
                    entry.use_name
                ),
                &format!("Remove '{item}' from the entry's `allowUntested`."),
                entry_where(&entry.id, None),
            )
        })
        .collect()
}

fn unrecorded_target_problems(entry: &TargetEntrySettings) -> Vec<CliProblem> {
    if entry.allow_untested.is_empty() {
        return Vec::new();
    }

    vec![located_problem(
        "config.matrix.unrecorded-target",
        format!(
            "The compatibility matrix records no framework for the target '{}', so `allowUntested` has nothing to accept.",
            entry.use_name
        ),
        "Remove `allowUntested` from the entry.",
        entry_where(&entry.id, None),
    )]
}

fn libraries_in_use<'matrix>(
    entry: &TargetEntrySettings,
    target: &dyn Generator,
    record: &'matrix TargetCompatibility,
) -> Vec<&'matrix LibrarySupport> {
    // A refused selection is reported by the artefact check, which runs before this one.
    let Ok(artefacts) = select_artefacts(entry, target) else {
        return Vec::new();
    };

    record
        .libraries
        .iter()
        .flatten()
        .filter(|library| artefacts.contains(&library.artefact) && is_selected(entry, library))
        .collect()
}

fn is_selected(entry: &TargetEntrySettings, library: &LibrarySupport) -> bool {
    let Some(selector) = &library.selected_by else {
        return true;
    };
    let written =
        object_of(entry.options.as_ref()).and_then(|options| options.get(&selector.option));

    text_of(written) == Some(selector.value.as_str())
}

fn own_validators_library_problems(
    entry: &TargetEntrySettings,
    record: &TargetCompatibility,
    target: &dyn Generator,
    root: &Utf8Path,
) -> Result<Vec<CliProblem>, CliConfigError> {
    let Some(own_validator) = record.own_validators.first() else {
        return Ok(Vec::new());
    };

    if entry.link.contains_key("validators") {
        return Ok(Vec::new());
    }

    let Ok(artefacts) = select_artefacts(entry, target) else {
        return Ok(Vec::new());
    };

    if !artefacts.contains(OWN_VALIDATORS_ARTEFACT) {
        return Ok(Vec::new());
    }

    let where_ = entry_where(&entry.id, None);
    let problem = match read_installed_version(
        root,
        &own_validator.library,
        InstalledPackageRole::ValidatorLibrary,
        &where_,
    )? {
        InstalledVersionOutcome::Installed(_) => return Ok(Vec::new()),
        InstalledVersionOutcome::Refused(problem) => problem,
    };

    if problem.code != FRAMEWORK_MISSING_CODE {
        return Ok(vec![problem]);
    }

    Ok(vec![located_problem(
        "config.own-validators.library-missing",
        format!(
            "The target '{}' writes its own validators, which import '{}', and it is not installed in the project of the entry's output directory ({root}).",
            entry.use_name, own_validator.library
        ),
        &install_fix(root, &own_validator.library, DependencyKind::Runtime)?,
        where_,
    )])
}

fn known_ids<'record>(
    framework: &'record FrameworkSupport,
    libraries: &'record [LibrarySupport],
) -> Vec<&'record str> {
    std::iter::once(framework.id.as_str())
        .chain(libraries.iter().map(|library| library.id.as_str()))
        .collect()
}

/// The record the matrix holds for the entry's target; none for a target the matrix does not
/// record.
fn matrix_record_of<'matrix>(
    target: &dyn Generator,
    matrix: &'matrix CompatibilityMatrix,
) -> Option<&'matrix TargetCompatibility> {
    let package = match target.metadata().compatibility? {
        CompatibilityKey::Server(package) | CompatibilityKey::Client(package) => package,
        // A native entry is checked by the module of its ecosystem.
        CompatibilityKey::Native { .. } => return None,
    };

    matrix
        .all_targets()
        .find(|record| record.package == package)
}

fn tested_majors_of(framework: &FrameworkSupport) -> Vec<u32> {
    framework.tested.iter().map(|tested| tested.major).collect()
}

/// The tested majors of `framework`, as a message lists them.
pub(crate) fn majors_text_of(framework: &FrameworkSupport) -> String {
    tested_texts(&tested_majors_of(framework)).join(", ")
}

/// The framework of an `allowUntested` item: the text before its last `@`, all but the last
/// character when it has none, as `slice(0, lastIndexOf("@"))` does.
fn framework_id_of(item: &str) -> &str {
    if let Some(at) = item.rfind('@') {
        return item.get(..at).unwrap_or_default();
    }

    item.char_indices()
        .next_back()
        .map_or("", |(last, _)| item.get(..last).unwrap_or_default())
}
