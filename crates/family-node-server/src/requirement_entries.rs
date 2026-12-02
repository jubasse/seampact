//! The route table entry of a right or rule an operation asks.

use seampact_ir::{
    Bucket, ContractIr, ErrorCode, ProofPlacement, Requirement, RightRequirement, RuleRequirement,
};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet, refuse_unknown_value_at,
};

use crate::access_entries::{subject_type, value_source};
use crate::route_table_source::{SourceValue, json_value};

/// The entry of a right or rule `requirement` asks; a form the runtime does not read is pushed on
/// `refusals`, and an unknown requirement's entry is `null`.
pub fn requirement_entry(
    ir: &ContractIr,
    requirement: &Requirement,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    match requirement {
        Requirement::Unknown(unknown) => {
            refusals.push(refuse_unknown_value_at(
                &location.below(&["kind"]),
                unknown.tag(),
            ));

            SourceValue::Null
        }
        Requirement::Right(right) => right_entry(ir, right, location, refusals),
        Requirement::Rule(rule) => rule_entry(ir, rule, location, refusals),
    }
}

fn right_entry(
    ir: &ContractIr,
    requirement: &RightRequirement,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let right_id = requirement.right.as_str();
    let subject = requirement
        .subject
        .as_ref()
        .map_or(SourceValue::Undefined, |subject| {
            SourceValue::object([
                ("type", SourceValue::text(subject_type(ir, right_id))),
                (
                    "source",
                    value_source(&subject.source, &location.below(&["subject"]), refusals),
                ),
            ])
        });
    let errors = ir
        .rights
        .get(right_id)
        .map_or(&[][..], |right| right.errors.as_slice());

    SourceValue::object([
        ("kind", SourceValue::text("right")),
        ("name", SourceValue::text(right_id)),
        ("params", json_value(requirement.params.as_ref())),
        ("subject", subject),
        ("errors", error_codes_value(errors)),
    ])
}

fn rule_entry(
    ir: &ContractIr,
    requirement: &RuleRequirement,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let rule = ir.rules.get(requirement.rule.as_str());
    let proof = rule.and_then(|rule| rule.proof.as_ref());

    if let Some(proof) = proof.filter(|proof| proof.r#in != ProofPlacement::Body) {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::RuleProofPlacement,
            &format!("A rule proof in '{}'", proof.r#in.as_str()),
            location,
        ));
    }

    let bucket = requirement
        .bucket
        .as_ref()
        .and_then(|bucket| ir.buckets.get(bucket.as_str()));
    let errors = rule.map_or(&[][..], |rule| rule.errors.as_slice());

    SourceValue::object([
        ("kind", SourceValue::text("rule")),
        ("name", SourceValue::text(requirement.rule.as_str())),
        ("params", json_value(requirement.params.as_ref())),
        (
            "proof",
            SourceValue::optional_text(proof.map(|proof| proof.name.as_str())),
        ),
        (
            "bucket",
            bucket.map_or(SourceValue::Undefined, |bucket| {
                bucket_value(bucket, location, refusals)
            }),
        ),
        ("errors", error_codes_value(errors)),
    ])
}

fn bucket_value(
    bucket: &Bucket,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let bucket_location = location.below(&["bucket"]);
    let key = bucket
        .key
        .iter()
        .map(|source| value_source(source, &bucket_location, refusals))
        .collect();

    SourceValue::object([
        ("id", SourceValue::text(bucket.id.as_str())),
        ("key", SourceValue::List(key)),
        (
            "limit",
            bucket
                .limit
                .map_or(SourceValue::Undefined, SourceValue::integer),
        ),
        (
            "windowMs",
            bucket
                .window_ms
                .map_or(SourceValue::Undefined, SourceValue::integer),
        ),
    ])
}

fn error_codes_value(codes: &[ErrorCode]) -> SourceValue {
    SourceValue::List(
        codes
            .iter()
            .map(|code| SourceValue::text(code.as_str()))
            .collect(),
    )
}
