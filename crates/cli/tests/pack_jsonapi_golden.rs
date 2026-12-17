//! The golden of `@seampact/pack-jsonapi` on the Laravel target: a notes contract whose records are
//! JSON:API resource objects, whose list pages with `page[number]` and `page[size]`, and whose health
//! route keeps the bare format, so the media type, the record and page slots and the mixed error
//! formats are written. The files under `fixtures/golden/pack-jsonapi/expected` are the compiled
//! IR, the OpenAPI document and the generated PHP; `UPDATE_PACK_JSONAPI_GOLDEN=1` rewrites them.

mod common;
mod golden_support;

use common::TestResult;
use golden_support::PackGolden;

const GOLDEN: PackGolden = PackGolden {
    fixture: concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/golden/pack-jsonapi"
    ),
    pack: "pack-jsonapi",
    api: "notes",
    update_variable: "UPDATE_PACK_JSONAPI_GOLDEN",
};

#[test]
fn the_jsonapi_pack_generates_for_laravel_with_record_slots_and_page_links() -> TestResult {
    GOLDEN.check()
}
