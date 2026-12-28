//! The `FastAPI` app, built as `scripts/consumers/targets/fastapi/README.md` says: installed from the
//! wheels of the checkout, assembled, generated and served.

use camino::Utf8PathBuf;

use super::app_run::{AppRun, run_step};
use super::drf::check_drf;
use super::http_suite_app::{
    INPUT_RULES_BUNDLE, PACK_LARAVEL_BUNDLE, REFERENCE_BUNDLE, SuiteApp, Variant,
    generate_and_check,
};

pub const BUILD_WHEELS: &str = "scripts/consumers/python/build-wheels.sh";
pub const REQUIREMENTS: &str = "scripts/consumers/python/requirements.sh";
pub const INSTALL: &str = "scripts/consumers/python/install.sh";

/// ruff, mypy and pyright over what one Python app generated, with the tools of `python/`.
pub const PYTHON_STATIC_CHECKS: &str = "scripts/consumers/python/static-checks.sh";

/// The variable the suite finds the virtual environment with.
const ENVIRONMENT_VARIABLE: &str = "SEAMPACT_FASTAPI_VENV";

pub const FASTAPI: SuiteApp = SuiteApp {
    target: "fastapi",
    bundles: &[REFERENCE_BUNDLE, PACK_LARAVEL_BUNDLE, INPUT_RULES_BUNDLE],
    variants: &[
        Variant {
            name: "",
            variable: "SEAMPACT_FASTAPI_APP",
        },
        Variant {
            name: "allow-listed",
            variable: "SEAMPACT_FASTAPI_ALLOW_LISTED_APP",
        },
        Variant {
            name: "route-check-off",
            variable: "SEAMPACT_FASTAPI_ROUTE_CHECK_OFF_APP",
        },
        Variant {
            name: "hook-check-off",
            variable: "SEAMPACT_FASTAPI_HOOK_CHECK_OFF_APP",
        },
        Variant {
            name: "pack-laravel",
            variable: "SEAMPACT_FASTAPI_PACK_APP",
        },
    ],
    reports_variable: "SEAMPACT_FASTAPI_REPORTS",
};

/// Installs the environment, assembles, generates and statically checks each app, those of DRF
/// too, then runs the http suite over the `FastAPI` ones.
pub fn run_fastapi(run: &AppRun<'_>) -> anyhow::Result<()> {
    let environment = install_environment(run)?;
    let seampact = environment.join("bin/seampact");

    FASTAPI.assemble(run, |app| {
        generate_and_check(run, &seampact, app)?;

        run.check_statically(PYTHON_STATIC_CHECKS, app, &[])
    })?;
    check_drf(run)?;

    FASTAPI.run_suite(run, &[(ENVIRONMENT_VARIABLE, &environment)])
}

/// The virtual environment a user installs: the third party pinned by hash from the lock file, the
/// seampact packages from their wheels. Answers its directory.
fn install_environment(run: &AppRun<'_>) -> anyhow::Result<Utf8PathBuf> {
    let wheels = run.work.join("wheels");
    let requirements = run.work.join("requirements.txt");
    let environment = run.work.join("venv");

    let mut build = run.script(BUILD_WHEELS);

    build.arg(&wheels);
    run_step("build the wheels", &mut build)?;

    let mut pin = run.script(REQUIREMENTS);

    pin.arg(&requirements)
        .args(["seampact-fastapi", "generate", "uvicorn"]);
    run_step("pin the requirements", &mut pin)?;

    let mut install = run.script(INSTALL);

    install
        .args([&environment, &requirements, &wheels])
        .arg("seampact-fastapi[generate]");
    run_step("install from the wheels", &mut install)?;

    let mut webhooks = run.command(environment.join("bin/python"));

    webhooks
        .args([
            "-m",
            "pip",
            "install",
            "--no-input",
            "--disable-pip-version-check",
            "--no-index",
            "--find-links",
        ])
        .arg(&wheels)
        .arg("seampact-signed-webhooks");
    run_step("install seampact-signed-webhooks", &mut webhooks)?;

    Ok(environment)
}
