//! The command line of `cargo xtask ci app`, and the app it runs.

use std::process::ExitCode;

use anyhow::Context;
use camino::Utf8Path;

use super::app_run::AppRun;
use super::fastapi::run_fastapi;
use super::laravel::run_laravel;
use super::packed_consumer::{NODE_TARGET, REACT_TARGET, run_consumer};
use super::spring::run_spring;
use super::work_directory::{WorkDirectory, absolute_path};
use crate::ci::selection_table::{ALL_APPS, Family};
use crate::prerequisite::missing_node_modules_problem;
use crate::usage_error;

/// What one `ci app` run is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppRequest {
    pub name: String,
    pub binary: String,
    pub directory: Option<String>,
}

/// The request of `app <name> --binary <file> [--dir <new>]`, or `None` when the arguments are not
/// that.
pub fn app_request(arguments: &[String]) -> Option<AppRequest> {
    let (name, binary, directory) = match arguments {
        [name, binary_flag, binary] if binary_flag == "--binary" => (name, binary, None),
        [name, binary_flag, binary, directory_flag, directory]
            if binary_flag == "--binary" && directory_flag == "--dir" =>
        {
            (name, binary, Some(directory))
        }
        _ => return None,
    };

    if binary.is_empty() || directory.is_some_and(String::is_empty) {
        return None;
    }

    Some(AppRequest {
        name: name.clone(),
        binary: binary.clone(),
        directory: directory.cloned(),
    })
}

/// Builds and checks the app `request` names, one `ci plan` writes in its `apps` output.
pub fn run_app(workspace_root: &Utf8Path, request: &AppRequest) -> anyhow::Result<ExitCode> {
    let name = request.name.as_str();
    let Some(family) = family_named(name) else {
        let known: Vec<&str> = ALL_APPS.iter().map(|family| family.as_str()).collect();
        let problem = format!("`{name}` is no app: name one of {}", known.join(", "));

        return Ok(usage_error(Some(&problem)));
    };
    let binary = absolute_path(&request.binary)?;

    if !binary.is_file() {
        anyhow::bail!("--binary {binary} is no file: build it with ci binary --out <file>");
    }

    if runs_node(family)
        && let Some(problem) = missing_node_modules_problem(workspace_root)
    {
        anyhow::bail!("ci app {name}: {problem}");
    }

    let work = WorkDirectory::create(name, request.directory.as_deref())?;
    let run = AppRun {
        repository: workspace_root,
        binary,
        work: work.path().to_owned(),
    };

    println!("ci app: {name} in {}", run.work);

    build_app(family, &run)
        .with_context(|| format!("ci app {name}: what it built is left in {}", run.work))?;
    work.discard()?;

    println!("ci app: {name} passes");

    Ok(ExitCode::SUCCESS)
}

fn family_named(name: &str) -> Option<Family> {
    ALL_APPS
        .iter()
        .copied()
        .find(|family| family.as_str() == name)
}

/// Whether the app needs the repository's `node_modules`, for its scripts or its suite.
fn runs_node(family: Family) -> bool {
    match family {
        Family::Node | Family::React | Family::Fastapi | Family::Laravel => true,
        Family::Spring => false,
    }
}

fn build_app(family: Family, run: &AppRun<'_>) -> anyhow::Result<()> {
    match family {
        Family::Node => run_consumer(run, NODE_TARGET),
        Family::React => run_consumer(run, REACT_TARGET),
        Family::Fastapi => run_fastapi(run),
        Family::Laravel => run_laravel(run),
        Family::Spring => run_spring(run),
    }
}

#[cfg(test)]
mod tests {
    use super::super::drf::DRF;
    use super::super::fastapi::{
        BUILD_WHEELS, FASTAPI, INSTALL, PYTHON_STATIC_CHECKS, REQUIREMENTS,
    };
    use super::super::http_suite_app::BUNDLE_SCRIPT;
    use super::super::laravel::{COMPOSER_WITH_RETRY, LARAVEL, PHP_STATIC_CHECKS};
    use super::super::packed_consumer::CONSUMER_CLI;
    use super::super::spring::{ASSEMBLE, SPRING_STATIC_CHECKS};
    use super::*;

    fn arguments(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn an_app_needs_a_name_and_a_binary_and_takes_a_directory() {
        let request = app_request(&arguments("node --binary b")).unwrap();
        let placed = app_request(&arguments("node --binary b --dir d")).unwrap();

        assert_eq!(
            (request.name.as_str(), request.binary.as_str()),
            ("node", "b")
        );
        assert_eq!(request.directory, None);
        assert_eq!(placed.directory.as_deref(), Some("d"));

        for refused in [
            "",
            "node",
            "node --binary",
            "node --dir d",
            "node --binary b --dir",
            "node --binary b --binary c",
        ] {
            assert!(app_request(&arguments(refused)).is_none(), "{refused}");
        }
    }

    #[test]
    fn every_app_the_plan_writes_has_a_name_here_and_nothing_else_has() {
        for family in ALL_APPS {
            assert_eq!(family_named(family.as_str()), Some(*family));
        }

        assert_eq!(family_named("hono"), None);
    }

    #[test]
    fn every_file_an_app_runs_is_in_the_repository() {
        let repository = crate::workspace_root().unwrap();
        let mut files = vec![
            CONSUMER_CLI.to_owned(),
            BUNDLE_SCRIPT.to_owned(),
            COMPOSER_WITH_RETRY.to_owned(),
            PHP_STATIC_CHECKS.to_owned(),
            PYTHON_STATIC_CHECKS.to_owned(),
            SPRING_STATIC_CHECKS.to_owned(),
            BUILD_WHEELS.to_owned(),
            REQUIREMENTS.to_owned(),
            INSTALL.to_owned(),
            ASSEMBLE.to_owned(),
        ];

        for app in [LARAVEL, FASTAPI, DRF] {
            files.push(app.assemble_script());
            files.push(app.suite_config());
        }

        for file in files {
            assert!(repository.join(&file).is_file(), "{file}");
        }
    }
}
