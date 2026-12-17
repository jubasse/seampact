//! The golden of `@seampact/pack-laravel`: a notes contract that binds nothing for a schema-invalid
//! input compiles, documents and generates for the Laravel target, so the pack's 422 body, whose
//! `errors` member is a map, is written. The files under `fixtures/pack-laravel-422/expected` are
//! the compiled IR, the OpenAPI document and the generated PHP; `UPDATE_PACK_LARAVEL_GOLDEN=1`
//! rewrites them.

mod common;
mod golden_support;

use common::TestResult;
use golden_support::PackGolden;

const GOLDEN: PackGolden = PackGolden {
    fixture: concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/pack-laravel-422"
    ),
    pack: "pack-laravel",
    api: "notes",
    update_variable: "UPDATE_PACK_LARAVEL_GOLDEN",
};

#[test]
fn the_laravel_pack_writes_its_422_body_with_a_map_for_the_errors() -> TestResult {
    GOLDEN.check()
}
