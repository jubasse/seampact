//! What the yup validators write beside the shared validators layout.

use seampact_target::LinkStyle;

/// The style of the `validators` link: every export is a yup schema or a Standard Schema over
/// one, so a Standard Schema value.
pub const YUP_VALIDATOR_STYLE: LinkStyle = LinkStyle::StandardSchema;

/// The import every module starts with.
pub const YUP_IMPORT: &str = r#"import * as yup from "yup";"#;
