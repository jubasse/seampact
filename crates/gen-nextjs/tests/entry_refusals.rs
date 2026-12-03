//! What a Next.js entry asks and the target refuses by name, on the reference contract.

use seampact_family_node_server::{NodeServerOptions, PlacementEntry};
use seampact_gen_nextjs::NEXTJS_FRAMEWORK;
use seampact_ir::ContractIr;
use seampact_target::{
    FrameworkRouteAllowance, FrameworkRouteCheck, FrameworkRouteScope, NO_MOUNT, RouteCheckOrigin,
};
use seampact_target_testing::{TestResult, reference_ir_with};
use serde_json::Value;

const REFERENCE_API: &str = "tasks";

fn no_codes() -> Vec<String> {
    Vec::new()
}

fn refusal_codes(
    ir: &ContractIr,
    options: &NodeServerOptions,
    framework_routes: &FrameworkRouteCheck,
    mount: &str,
) -> TestResult<Vec<String>> {
    let entry_refusals = NEXTJS_FRAMEWORK
        .entry_refusals
        .ok_or("the Next.js framework declares no entry refusals")?;
    let refusals = entry_refusals(&PlacementEntry {
        ir,
        options,
        framework_routes,
        mount,
    });

    Ok(refusals.into_iter().map(|refusal| refusal.code).collect())
}

fn reference_without_prefixes() -> TestResult<ContractIr> {
    reference_ir_with(REFERENCE_API, |document| {
        let surfaces = document
            .pointer_mut("/api/surfaces")
            .and_then(Value::as_object_mut)
            .ok_or("the IR has no surfaces")?;

        for surface in surfaces.values_mut() {
            surface["prefix"] = Value::String(String::new());
        }

        Ok(())
    })
}

#[test]
fn the_reference_entry_is_accepted() -> TestResult {
    let ir = reference_ir_with(REFERENCE_API, |_| Ok(()))?;
    let codes = refusal_codes(
        &ir,
        &NodeServerOptions::default(),
        &FrameworkRouteCheck::DEFAULT,
        NO_MOUNT,
    )?;

    assert!(codes.is_empty(), "{codes:?}");

    Ok(())
}

#[test]
fn a_framework_routes_allow_list_is_refused() -> TestResult {
    let ir = reference_ir_with(REFERENCE_API, |_| Ok(()))?;
    let allow_list = FrameworkRouteCheck::On {
        allowed: vec![FrameworkRouteAllowance {
            method: None,
            path: "/v1/health".to_owned(),
            reason: "the app's probe".to_owned(),
        }],
        scope: FrameworkRouteScope::Contract,
        origin: RouteCheckOrigin::Default,
    };

    assert_eq!(
        refusal_codes(&ir, &NodeServerOptions::default(), &allow_list, NO_MOUNT)?,
        ["frameworkRoutes.unsupported"]
    );

    Ok(())
}

#[test]
fn a_written_boot_check_is_refused_unless_it_is_off() -> TestResult {
    let ir = reference_ir_with(REFERENCE_API, |_| Ok(()))?;
    let written = FrameworkRouteCheck::On {
        allowed: Vec::new(),
        scope: FrameworkRouteScope::Strict,
        origin: RouteCheckOrigin::Written,
    };
    let options = NodeServerOptions::default();

    assert_eq!(
        refusal_codes(&ir, &options, &written, NO_MOUNT)?,
        ["artefacts.bootCheck.frameworkRoutes.unsupported"]
    );
    assert_eq!(
        refusal_codes(&ir, &options, &FrameworkRouteCheck::Off, NO_MOUNT)?,
        no_codes()
    );

    Ok(())
}

#[test]
fn an_empty_mounted_base_path_is_refused_until_the_entry_mounts_the_api() -> TestResult {
    let ir = reference_without_prefixes()?;
    let options = NodeServerOptions::default();

    assert_eq!(
        refusal_codes(&ir, &options, &FrameworkRouteCheck::DEFAULT, NO_MOUNT)?,
        ["path.base.empty.unsupported"]
    );
    assert_eq!(
        refusal_codes(&ir, &options, &FrameworkRouteCheck::DEFAULT, "/api")?,
        no_codes()
    );

    Ok(())
}

#[test]
fn catch_all_false_is_refused() -> TestResult {
    let ir = reference_ir_with(REFERENCE_API, |_| Ok(()))?;
    let options = NodeServerOptions {
        catch_all: false,
        ..NodeServerOptions::default()
    };

    assert_eq!(
        refusal_codes(&ir, &options, &FrameworkRouteCheck::DEFAULT, NO_MOUNT)?,
        ["options.catchAll.unsupported"]
    );

    Ok(())
}
