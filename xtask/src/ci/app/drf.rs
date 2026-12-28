//! The DRF apps, assembled and generated for their static checks alone: the fast tier runs no DRF
//! suite.

use super::app_run::AppRun;
use super::fastapi::PYTHON_STATIC_CHECKS;
use super::http_suite_app::{
    INPUT_RULES_BUNDLE, PACK_LARAVEL_BUNDLE, REFERENCE_BUNDLE, SuiteApp, Variant,
    generate_and_check,
};

pub const DRF: SuiteApp = SuiteApp {
    target: "drf",
    bundles: &[REFERENCE_BUNDLE, PACK_LARAVEL_BUNDLE, INPUT_RULES_BUNDLE],
    variants: &[
        Variant {
            name: "",
            variable: "SEAMPACT_DRF_APP",
        },
        Variant {
            name: "allow-listed",
            variable: "SEAMPACT_DRF_ALLOW_LISTED_APP",
        },
        Variant {
            name: "route-check-off",
            variable: "SEAMPACT_DRF_ROUTE_CHECK_OFF_APP",
        },
        Variant {
            name: "hook-check-off",
            variable: "SEAMPACT_DRF_HOOK_CHECK_OFF_APP",
        },
        Variant {
            name: "pack-laravel",
            variable: "SEAMPACT_DRF_PACK_APP",
        },
    ],
    reports_variable: "SEAMPACT_DRF_REPORTS",
};

/// Assembles each DRF app beside the `FastAPI` ones, generates it with the binary of the change and
/// checks what it wrote.
pub fn check_drf(run: &AppRun<'_>) -> anyhow::Result<()> {
    let drf_run = AppRun {
        work: run.work.join("drf"),
        ..run.clone()
    };

    DRF.assemble(&drf_run, |app| {
        generate_and_check(&drf_run, &drf_run.binary, app)?;

        drf_run.check_statically(PYTHON_STATIC_CHECKS, app, &[])
    })
}
