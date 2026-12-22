//! The golden IR of each first-party pack, as the suites read it.
#![allow(
    clippy::unwrap_used,
    reason = "a helper fails the test as the test would"
)]

use std::fs;

use camino::Utf8PathBuf;
use seampact_ir::{ContractIr, PagingStyle, WireFormat};
use seampact_json::JsonValue;

pub fn value(text: &str) -> JsonValue {
    serde_json::from_str(text).unwrap()
}

fn contract(file: &str) -> ContractIr {
    let path = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);

    serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap()
}

/// The contracts an app of a pack serves: the api, which applies the pack, then the service.
pub struct PackContracts {
    pub api: ContractIr,
    pub service: ContractIr,
    layer: String,
}

impl PackContracts {
    /// JSON:API has no golden: the TypeScript emitter writes no JSON:API document.
    pub fn of(pack: &str) -> Self {
        let directory = if pack == "jsonapi" {
            "scripts/consumers/targets/laravel/pack-jsonapi/ir".to_owned()
        } else {
            format!("fixtures/golden/pack-{pack}")
        };

        Self {
            api: contract(&format!("{directory}/tasks.ir.json")),
            service: contract(&format!("{directory}/tasksService.ir.json")),
            layer: format!("pack:@seampact/pack-{pack}"),
        }
    }

    /// The reference's contracts: the `bare` format and the shared cursor paging style.
    #[allow(dead_code, reason = "not every test binary uses every helper")]
    pub fn reference() -> Self {
        Self {
            api: contract("fixtures/golden/reference/tasks.ir.json"),
            service: contract("fixtures/golden/reference/tasksService.ir.json"),
            layer: "shared".to_owned(),
        }
    }

    /// The pack's format, or `bare` for a pack that only sets a paging style.
    pub fn format(&self) -> &WireFormat {
        let formats = &self.api.formats;

        formats
            .values()
            .find(|format| format.origin.layer.to_string() == self.layer)
            .or_else(|| formats.get("bare"))
            .unwrap()
    }

    pub fn paging(&self) -> Option<&PagingStyle> {
        self.api
            .pagings
            .values()
            .find(|paging| paging.origin.layer.to_string() == self.layer)
    }

    pub fn contracts(&self) -> [&ContractIr; 2] {
        [&self.api, &self.service]
    }

    /// The formats the routes answer in: a route may keep `bare` under the pack's.
    pub fn route_formats(&self) -> Vec<&WireFormat> {
        self.contracts()
            .into_iter()
            .flat_map(|contract| {
                contract
                    .operations
                    .iter()
                    .filter_map(|operation| contract.formats.get(operation.format.as_str()))
            })
            .collect()
    }
}
