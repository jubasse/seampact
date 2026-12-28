//! The Laravel app, built as `scripts/consumers/targets/laravel/README.md` says. Its variant over
//! `seampact/laravel-spatie` is the night run's.

use camino::Utf8Path;

use super::app_run::{AppRun, run_step};
use super::http_suite_app::{
    Bundle, INPUT_RULES_BUNDLE, PACK_LARAVEL_BUNDLE, REFERENCE_BUNDLE, SuiteApp, Variant,
    generate_and_check,
};

/// `composer`, run again once after a network error.
pub const COMPOSER_WITH_RETRY: &str = ".github/actions/composer-cache/composer-with-retry.sh";

/// `php -l` and `PHPStan` over what one app generated; its variants share the tools it installs.
pub const PHP_STATIC_CHECKS: &str = "scripts/consumers/php/static-checks.sh";

pub const LARAVEL: SuiteApp = SuiteApp {
    target: "laravel",
    bundles: &[
        REFERENCE_BUNDLE,
        PACK_LARAVEL_BUNDLE,
        INPUT_RULES_BUNDLE,
        Bundle {
            name: "pack-jsonapi",
            arguments: &[
                "scripts/consumers/targets/laravel/pack-jsonapi/contract",
                "pack-jsonapi",
            ],
        },
    ],
    variants: &[
        Variant {
            name: "",
            variable: "SEAMPACT_LARAVEL_APP",
        },
        Variant {
            name: "allow-listed",
            variable: "SEAMPACT_LARAVEL_ALLOW_LISTED_APP",
        },
        Variant {
            name: "route-check-off",
            variable: "SEAMPACT_LARAVEL_ROUTE_CHECK_OFF_APP",
        },
        Variant {
            name: "hook-check-off",
            variable: "SEAMPACT_LARAVEL_HOOK_CHECK_OFF_APP",
        },
        Variant {
            name: "pack-laravel",
            variable: "SEAMPACT_LARAVEL_PACK_APP",
        },
        Variant {
            name: "pack-jsonapi",
            variable: "SEAMPACT_LARAVEL_JSONAPI_APP",
        },
    ],
    reports_variable: "SEAMPACT_LARAVEL_REPORTS",
};

/// Assembles the apps, installs and generates each, then runs the http suite over them.
pub fn run_laravel(run: &AppRun<'_>) -> anyhow::Result<()> {
    LARAVEL.assemble(run, |app| install_and_generate(run, app))?;

    LARAVEL.run_suite(run, &[])
}

fn install_and_generate(run: &AppRun<'_>, app: &Utf8Path) -> anyhow::Result<()> {
    let mut update = run.script(COMPOSER_WITH_RETRY);

    update
        .args([
            "update",
            "--no-interaction",
            "--no-progress",
            "--no-plugins",
            "--no-scripts",
        ])
        .current_dir(app);

    run_step(&format!("composer update in {app}"), &mut update)?;
    generate_and_check(run, &app.join("vendor/bin/seampact"), app)?;

    run.check_statically(PHP_STATIC_CHECKS, app, &[])?;

    for cache in ["route:cache", "config:cache"] {
        let mut artisan = run.command("php");

        artisan.args(["artisan", cache]).current_dir(app);

        run_step(&format!("artisan {cache} in {app}"), &mut artisan)?;
    }

    Ok(())
}
