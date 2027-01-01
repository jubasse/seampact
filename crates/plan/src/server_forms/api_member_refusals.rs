//! The members of the api a native target refuses by name, which no operation filter clears.

use seampact_ir::{ContractIr, UrlForm};
use seampact_target::IrLocation;

use super::pending_form::arrival_of;
use super::{ABSOLUTE_URLS_FIX, Delivery, EXTENSION_KEYS_FIX, FormRelease, PendingForm, Refusals};

/// Refuses absolute URLs when `releases` lists them, and typed extension values.
pub fn refuse_api_members(ir: &ContractIr, releases: &[FormRelease], refusals: &mut Refusals) {
    let urls = &ir.api.wire.urls;
    let urls_at = IrLocation::root().below(&["api", "wire", "urls"]);

    match urls {
        UrlForm::Absolute => {
            if let Some(arrival) = arrival_of(releases, PendingForm::AbsoluteUrls) {
                refusals.pending(
                    "urls.absolute",
                    "Absolute URLs (`api.wire.urls: absolute`)",
                    &urls_at,
                    arrival,
                    ABSOLUTE_URLS_FIX,
                );
            }
        }
        UrlForm::Relative => {}
        UrlForm::Unknown(_) => refusals.unknown_value(&urls_at, urls.as_str()),
    }

    if !ir.extension_keys.is_empty() {
        refusals.waiting_with_fix(
            "extensionKeys",
            "Typed extension values",
            &IrLocation::root().below(&["extensionKeys"]),
            Delivery::AfterOneZero,
            EXTENSION_KEYS_FIX,
        );
    }
}
