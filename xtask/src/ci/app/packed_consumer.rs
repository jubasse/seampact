//! The Node and React apps: consumers of the packed packages, which `scripts/consumers/cli.ts` runs
//! whole (install, generate, check, typecheck, test).

use super::app_run::{AppRun, run_step};

pub const CONSUMER_CLI: &str = "scripts/consumers/cli.ts";

/// The targets of `scripts/consumers/targets` that stand for the two families.
pub const NODE_TARGET: &str = "hono";
pub const REACT_TARGET: &str = "react-tanstack";

/// Builds and tests the consumer of `target`.
pub fn run_consumer(run: &AppRun<'_>, target: &str) -> anyhow::Result<()> {
    let directory = run.work.join("consumer");
    let mut consumer = run.command("node");

    consumer.args([
        CONSUMER_CLI,
        "--target",
        target,
        "--dir",
        directory.as_str(),
    ]);

    run_step(&format!("the {target} consumer"), &mut consumer)
}
