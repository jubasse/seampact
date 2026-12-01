//! What the zod validators write beside the shared validators layout.

use seampact_target::LinkStyle;

/// The style of the `validators` link: every export is a zod schema, so a Standard Schema value.
pub const ZOD_VALIDATOR_STYLE: LinkStyle = LinkStyle::StandardSchema;

/// The import every module starts with.
pub const ZOD_IMPORT: &str = r#"import { z } from "zod";"#;
