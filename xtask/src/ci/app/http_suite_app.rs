//! What the Laravel and `FastAPI` apps share: the contracts bundled, each app the shared http suite
//! needs assembled and generated, then the suite over them. The DRF apps share the first two.

use camino::{Utf8Path, Utf8PathBuf};

use super::app_run::{AppRun, run_step};

pub const BUNDLE_SCRIPT: &str = "scripts/consumers/php/bundle.sh";

/// The bundle of the apps that no pack variant names.
const REFERENCE_BUNDLE_NAME: &str = "reference";

/// A variant built from a contract pack is named after its bundle.
const PACK_PREFIX: &str = "pack-";

pub const REFERENCE_BUNDLE: Bundle = Bundle {
    name: REFERENCE_BUNDLE_NAME,
    arguments: &[],
};

pub const PACK_LARAVEL_BUNDLE: Bundle = Bundle {
    name: "pack-laravel",
    arguments: &["fixtures/golden/pack-laravel/contract"],
};

pub const INPUT_RULES_BUNDLE: Bundle = Bundle {
    name: "input-rules",
    arguments: &["crates/test-server/contracts/input-rules"],
};

/// A contract `bundle.sh` bundles into `bundles/<name>`, where `assemble.sh` reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bundle {
    pub name: &'static str,
    /// The contract directory of the repository, then the pack applied to it; none for the
    /// reference contract.
    pub arguments: &'static [&'static str],
}

/// One app of a suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variant {
    /// The variant `assemble.sh` takes; empty for the default app.
    pub name: &'static str,
    /// The variable the suite reads the app's directory from.
    pub variable: &'static str,
}

impl Variant {
    /// Where `assemble.sh` puts the app.
    fn directory(self, work: &Utf8Path) -> Utf8PathBuf {
        if self.name.is_empty() {
            return work.join("app");
        }

        work.join(format!("app-{}", self.name))
    }

    /// The bundle the app is assembled from.
    fn bundle_name(self) -> &'static str {
        if self.name.starts_with(PACK_PREFIX) {
            return self.name;
        }

        REFERENCE_BUNDLE_NAME
    }
}

/// An app the shared http suite serves, with the variant apps its cases need.
#[derive(Debug, Clone, Copy)]
pub struct SuiteApp {
    /// The directory of `scripts/consumers/targets`.
    pub target: &'static str,
    pub bundles: &'static [Bundle],
    pub variants: &'static [Variant],
    /// The variable the suite reads its report directory from.
    pub reports_variable: &'static str,
}

impl SuiteApp {
    pub fn assemble_script(self) -> String {
        format!("scripts/consumers/targets/{}/assemble.sh", self.target)
    }

    pub fn suite_config(self) -> String {
        format!(
            "scripts/consumers/targets/{}/suite/vitest.config.ts",
            self.target
        )
    }

    /// Bundles the contracts, then assembles each app and hands its directory to `generate`.
    pub fn assemble(
        self,
        run: &AppRun<'_>,
        generate: impl Fn(&Utf8Path) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let bundles = run.work.join("bundles");

        for bundle in self.bundles {
            let mut bundling = run.script(BUNDLE_SCRIPT);

            bundling
                .arg(&run.binary)
                .arg(bundles.join(bundle.name))
                .args(bundle.arguments);

            run_step(&format!("bundle {}", bundle.name), &mut bundling)?;
        }

        for variant in self.variants {
            let app = variant.directory(&run.work);
            let mut assembling = run.script(&self.assemble_script());

            assembling
                .arg(&run.work)
                .arg(bundles.join(variant.bundle_name()));

            if !variant.name.is_empty() {
                assembling.arg(variant.name);
            }

            run_step(&format!("assemble {app}"), &mut assembling)?;
            generate(&app)?;
        }

        Ok(())
    }

    /// Runs the http suite over the assembled apps; `variables` are the ones of this target alone.
    pub fn run_suite(
        self,
        run: &AppRun<'_>,
        variables: &[(&str, &Utf8Path)],
    ) -> anyhow::Result<()> {
        let mut suite = run.command("pnpm");

        suite
            .args(["vitest", "run", "--config", &self.suite_config()])
            .env(self.reports_variable, run.work.join("reports"));

        for variant in self.variants {
            suite.env(variant.variable, variant.directory(&run.work));
        }

        for (name, value) in variables {
            suite.env(name, value);
        }

        run_step(&format!("the {} http suite", self.target), &mut suite)
    }
}

/// Generates with the app's own `seampact` command, then checks what it wrote, as a user does.
pub fn generate_and_check(
    run: &AppRun<'_>,
    seampact: &Utf8Path,
    app: &Utf8Path,
) -> anyhow::Result<()> {
    for command in ["generate", "check"] {
        let mut step = run.command(seampact);

        step.arg(command).current_dir(app);

        run_step(&format!("seampact {command} in {app}"), &mut step)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_variant_is_built_from_its_own_bundle_in_its_own_directory() {
        for (name, directory, bundle) in [
            ("", "/work/app", "reference"),
            ("allow-listed", "/work/app-allow-listed", "reference"),
            ("pack-jsonapi", "/work/app-pack-jsonapi", "pack-jsonapi"),
        ] {
            let variant = Variant {
                name,
                variable: "APP",
            };

            assert_eq!(variant.directory(Utf8Path::new("/work")), directory);
            assert_eq!(variant.bundle_name(), bundle);
        }
    }
}
