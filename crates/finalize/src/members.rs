//! The members finalize writes: `irVersion`, `irRevision`, the declaration `kinds` present, and the
//! must-understand `features` each operation uses, with their union on top.

use seampact_ir::{
    DeclarationKind, Feature, IR_REVISION, IR_VERSION,
    RELATIONSHIPS_FEATURE as RELATIONSHIPS_FEATURE_NAME,
};
use seampact_js::cmp_utf16;
use seampact_json::{JsonObject, JsonValue};

/// One must-understand feature: its name and whether an operation of the complete draft uses it.
#[derive(Debug, Clone)]
pub struct FeatureRow {
    /// The feature.
    pub feature: Feature,
    /// Whether the operation, read with the whole draft it belongs to, uses it.
    pub used_by: fn(&JsonObject, &JsonObject) -> bool,
}

const RELATIONSHIPS_FEATURE: Feature = Feature::from_static(RELATIONSHIPS_FEATURE_NAME);

// An operation uses `relationships` when its format declares the include request role: it renders the
// relationships it is asked for, or refuses the key.
fn uses_relationships(operation: &JsonObject, document: &JsonObject) -> bool {
    let Some(JsonValue::String(format)) = operation.get("format") else {
        return false;
    };
    let Some(JsonValue::Object(formats)) = document.get("formats") else {
        return false;
    };
    let Some(JsonValue::Object(format)) = formats.get(format.as_str()) else {
        return false;
    };
    let Some(JsonValue::Object(request)) = format.get("request") else {
        return false;
    };

    request.contains_key("include")
}

/// The member-to-feature table: the features whose members only some targets understand.
pub const FEATURE_TABLE: &[FeatureRow] = &[FeatureRow {
    feature: RELATIONSHIPS_FEATURE,
    used_by: uses_relationships,
}];

/// The top-level members finalize writes.
#[derive(Debug, Clone, PartialEq)]
pub struct FinalizeMembers {
    /// The `irVersion` member.
    pub ir_version: i64,
    /// The `irRevision` member.
    pub ir_revision: i64,
    /// The `kinds` member.
    pub kinds: Vec<DeclarationKind>,
    /// The `features` member.
    pub features: Vec<Feature>,
}

fn sorted_once(mut features: Vec<Feature>) -> Vec<Feature> {
    let mut once: Vec<Feature> = Vec::with_capacity(features.len());

    for feature in features.drain(..) {
        if !once.contains(&feature) {
            once.push(feature);
        }
    }

    once.sort_by(|left, right| cmp_utf16(left.as_str(), right.as_str()));

    once
}

/// The features an operation uses, sorted, each once.
#[must_use]
pub fn finalize_operation_features(
    operation: &JsonObject,
    document: &JsonObject,
    feature_table: &[FeatureRow],
) -> Vec<Feature> {
    let used: Vec<Feature> = feature_table
        .iter()
        .filter(|row| (row.used_by)(operation, document))
        .map(|row| row.feature.clone())
        .collect();

    sorted_once(used)
}

/// The top-level members, from the features each operation uses.
#[must_use]
pub fn finalize_members(operation_features: &[Vec<Feature>]) -> FinalizeMembers {
    let features: Vec<Feature> = operation_features.iter().flatten().cloned().collect();
    // An operation is an `httpOperation`, the one declaration kind of this irVersion.
    let kinds = if operation_features.is_empty() {
        Vec::new()
    } else {
        vec![DeclarationKind::HttpOperation]
    };

    FinalizeMembers {
        ir_version: IR_VERSION,
        ir_revision: IR_REVISION,
        kinds,
        features: sorted_once(features),
    }
}
