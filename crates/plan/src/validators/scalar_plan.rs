//! The plan of a scalar: its base type and the checks its refinements ask for.

use seampact_ir::{DecimalLiteral, Refinements, ScalarType, ScalarTypeUse};
use seampact_js::{FiniteNumber, js_number_of_text};
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, TargetFailure, refuse_inconsistent_ir,
    refuse_not_generated_yet, refuse_unknown_value_at,
};

use crate::refusal_code;
use crate::validators::integer_step::reduced_integer_step;
use crate::validators::type_plan::PlanContext;
use crate::validators::{ScalarBase, ScalarCheck, ScalarPlan, StringFormat, TypePlan};

/// The numeric bounds of an integer or a number, in the order their checks are written.
#[derive(Debug, Clone, Copy)]
enum BoundRule {
    Minimum,
    Maximum,
    ExclusiveMinimum,
    ExclusiveMaximum,
}

const BOUND_RULES: [BoundRule; 4] = [
    BoundRule::Minimum,
    BoundRule::Maximum,
    BoundRule::ExclusiveMinimum,
    BoundRule::ExclusiveMaximum,
];

impl BoundRule {
    const fn name(self) -> &'static str {
        match self {
            Self::Minimum => "minimum",
            Self::Maximum => "maximum",
            Self::ExclusiveMinimum => "exclusiveMinimum",
            Self::ExclusiveMaximum => "exclusiveMaximum",
        }
    }

    fn literal_of(self, refinements: &Refinements) -> Option<&DecimalLiteral> {
        match self {
            Self::Minimum => refinements.minimum.as_ref(),
            Self::Maximum => refinements.maximum.as_ref(),
            Self::ExclusiveMinimum => refinements.exclusive_minimum.as_ref(),
            Self::ExclusiveMaximum => refinements.exclusive_maximum.as_ref(),
        }
    }

    fn check(self, literal: &str) -> ScalarCheck {
        let literal = literal.to_owned();

        match self {
            Self::Minimum => ScalarCheck::Minimum { literal },
            Self::Maximum => ScalarCheck::Maximum { literal },
            Self::ExclusiveMinimum => ScalarCheck::ExclusiveMinimum { literal },
            Self::ExclusiveMaximum => ScalarCheck::ExclusiveMaximum { literal },
        }
    }
}

/// The base type of a scalar and the checks its format gives.
struct ScalarStart {
    base: ScalarBase,
    format_checks: Vec<ScalarCheck>,
}

pub(super) fn scalar_plan(
    type_use: &ScalarTypeUse,
    location: &IrLocation,
    context: &mut PlanContext<'_>,
) -> Result<TypePlan, TargetFailure> {
    refuse_scalar_forms(type_use, location, context.refusals);

    let start = scalar_base(type_use, location, context.refusals);
    let mut checks = length_checks(type_use, location, context.refusals);

    checks.extend(pattern_checks(type_use, location, context.refusals));
    checks.extend(bound_checks(type_use, location, context.refusals)?);

    let Some(start) = start else {
        return Ok(TypePlan::Refused);
    };
    let mut every_check = start.format_checks;

    every_check.extend(checks);

    Ok(TypePlan::Scalar(ScalarPlan {
        base: start.base,
        checks: every_check,
    }))
}

fn refuse_scalar_forms(
    type_use: &ScalarTypeUse,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) {
    if let Some(scalar) = &type_use.scalar {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ScalarNamed,
            &format!("The named format '{scalar}'"),
            &location.below(&["scalar"]),
        ));
    }

    if type_use.content.is_some() {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ScalarContent,
            "A JSON text field",
            &location.below(&["content"]),
        ));
    }
}

fn scalar_base(
    type_use: &ScalarTypeUse,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Option<ScalarStart> {
    if let Some(written_format) = &type_use.format {
        let format = if type_use.r#type == ScalarType::String {
            string_format(written_format)
        } else {
            None
        };

        if let Some(format) = format {
            return Some(ScalarStart {
                base: ScalarBase::String,
                format_checks: vec![ScalarCheck::Format {
                    format,
                    message: format_message(format).to_owned(),
                }],
            });
        }

        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::ScalarFormat,
            &format!("The format '{written_format}' of a {}", type_use.r#type),
            &location.below(&["format"]),
        ));

        return None;
    }

    let base = match &type_use.r#type {
        ScalarType::String => ScalarBase::String,
        ScalarType::Integer => ScalarBase::Integer,
        ScalarType::Number => ScalarBase::Number,
        ScalarType::Boolean => ScalarBase::Boolean,
        ScalarType::Unknown(value) => {
            refusals.push(refuse_unknown_value_at(
                &location.below(&["type"]),
                value.as_str(),
            ));

            return None;
        }
    };

    Some(ScalarStart {
        base,
        format_checks: Vec::new(),
    })
}

fn string_format(format: &str) -> Option<StringFormat> {
    match format {
        "uuid" => Some(StringFormat::Uuid),
        "date-time" => Some(StringFormat::DateTime),
        _ => None,
    }
}

const fn format_message(format: StringFormat) -> &'static str {
    match format {
        StringFormat::Uuid => "Expected a UUID: 8-4-4-4-12 hex digits.",
        // RFC 3339 with a time offset; a value without one is refused.
        StringFormat::DateTime => "Expected an RFC 3339 date-time with a time offset.",
    }
}

fn length_checks(
    type_use: &ScalarTypeUse,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<ScalarCheck> {
    let min_length = type_use.refinements.min_length;
    let max_length = type_use.refinements.max_length;

    if min_length.is_none() && max_length.is_none() {
        return Vec::new();
    }

    if type_use.r#type != ScalarType::String {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::SCALAR_LENGTH_MISPLACED,
            &format!("A length bound on a {}", type_use.r#type),
            &location.below(&["refinements"]),
        ));

        return Vec::new();
    }

    let mut checks = Vec::new();

    if let Some(limit) = min_length {
        checks.push(ScalarCheck::MinLength {
            limit,
            message: format!("Expected at least {}.", characters(limit)),
        });
    }

    if let Some(limit) = max_length {
        checks.push(ScalarCheck::MaxLength {
            limit,
            message: format!("Expected at most {}.", characters(limit)),
        });
    }

    checks
}

fn characters(count: i64) -> String {
    if count == 1 {
        return "1 character".to_owned();
    }

    format!("{count} characters")
}

fn pattern_checks(
    type_use: &ScalarTypeUse,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Vec<ScalarCheck> {
    let Some(pattern) = &type_use.refinements.pattern else {
        return Vec::new();
    };

    if type_use.r#type != ScalarType::String {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::SCALAR_PATTERN_MISPLACED,
            &format!("A pattern on a {}", type_use.r#type),
            &location.below(&["refinements", "pattern"]),
        ));

        return Vec::new();
    }

    vec![ScalarCheck::Pattern {
        normalized: pattern.normalized.clone(),
        message: format!("Expected a value matching {}.", pattern.source),
    }]
}

fn bound_checks(
    type_use: &ScalarTypeUse,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<ScalarCheck>, TargetFailure> {
    let refinements = &type_use.refinements;
    let refinements_location = location.below(&["refinements"]);
    let written: Vec<(BoundRule, &str)> = BOUND_RULES
        .iter()
        .filter_map(|rule| {
            rule.literal_of(refinements)
                .map(|literal| (*rule, literal.as_str()))
        })
        .collect();

    if written.is_empty() && refinements.multiple_of.is_none() {
        return Ok(Vec::new());
    }

    if !matches!(type_use.r#type, ScalarType::Integer | ScalarType::Number) {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::SCALAR_BOUND_MISPLACED,
            &format!("A numeric bound on a {}", type_use.r#type),
            &refinements_location,
        ));

        return Ok(Vec::new());
    }

    let mut checks: Vec<ScalarCheck> = written
        .into_iter()
        .filter(|(rule, literal)| {
            is_exact_literal(
                literal,
                &refinements_location.below(&[rule.name()]),
                refusals,
            )
        })
        .map(|(rule, literal)| rule.check(literal))
        .collect();

    if let Some(literal) = &refinements.multiple_of {
        checks.extend(multiple_of_checks(
            type_use,
            literal.as_str(),
            &refinements_location.below(&["multipleOf"]),
            refusals,
        )?);
    }

    Ok(checks)
}

fn multiple_of_checks(
    type_use: &ScalarTypeUse,
    literal: &str,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<ScalarCheck>, TargetFailure> {
    if type_use.r#type != ScalarType::Integer {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::SCALAR_MULTIPLE_OF_MISPLACED,
            &format!("A multipleOf step on a {}", type_use.r#type),
            location,
        ));

        return Ok(Vec::new());
    }

    let Some(integer_step) = reduced_integer_step(literal)? else {
        refusals.push(refuse_inconsistent_ir(
            refusal_code::SCALAR_MULTIPLE_OF_NOT_POSITIVE,
            &format!("The multipleOf step '{literal}', not above zero,"),
            location,
        ));

        return Ok(Vec::new());
    };

    Ok(vec![ScalarCheck::MultipleOf {
        literal: literal.to_owned(),
        integer_step,
        message: format!("Expected a multiple of {literal}."),
    }])
}

fn is_exact_literal(literal: &str, location: &IrLocation, refusals: &mut Vec<Refusal>) -> bool {
    if is_exact_number_literal(literal) {
        return true;
    }

    refusals.push(refuse_not_generated_yet(
        NotGeneratedForm::ScalarBoundInexact,
        &format!("The bound '{literal}', which a JavaScript number does not hold exactly,"),
        location,
    ));

    false
}

/// Whether `Number(literal)` is finite and `String(Number(literal))` writes `literal` back.
fn is_exact_number_literal(literal: &str) -> bool {
    FiniteNumber::new(js_number_of_text(literal)).is_some_and(|value| value.to_string() == literal)
}

#[cfg(test)]
mod tests {
    use seampact_ir::{ContractIr, TypeUse};
    use seampact_target_testing::reference_ir;

    use super::*;
    use crate::SchemaDirection;
    use crate::validators::validators_plan::tests::empty_layout;

    struct Planned {
        plan: TypePlan,
        refusals: Vec<Refusal>,
    }

    fn plan_scalar(written: &str) -> Planned {
        let ir: ContractIr = reference_ir("tasks").unwrap();
        let layout = empty_layout();
        let mut refusals = Vec::new();
        let TypeUse::Scalar(type_use) = serde_json::from_str(written).unwrap() else {
            panic!("a scalar type use is written");
        };
        let mut context = PlanContext {
            ir: &ir,
            layout: &layout,
            refusals: &mut refusals,
            direction: SchemaDirection::Input,
            written_forms: &[],
        };
        let plan = scalar_plan(
            &type_use,
            &IrLocation::schema_location("Task"),
            &mut context,
        )
        .unwrap();

        Planned { plan, refusals }
    }

    fn scalar_checks(planned: &Planned) -> &[ScalarCheck] {
        match &planned.plan {
            TypePlan::Scalar(scalar) => &scalar.checks,
            other => panic!("a scalar plan, got {other:?}"),
        }
    }

    fn codes(planned: &Planned) -> Vec<&str> {
        planned
            .refusals
            .iter()
            .map(|refusal| refusal.code.as_str())
            .collect()
    }

    #[test]
    fn counts_one_character_in_the_singular() {
        assert_eq!(characters(1), "1 character");
        assert_eq!(characters(0), "0 characters");
        assert_eq!(characters(2), "2 characters");
        assert_eq!(
            characters(9_007_199_254_740_991),
            "9007199254740991 characters"
        );
    }

    #[test]
    fn a_bound_is_exact_when_the_number_text_gives_it_back() {
        for literal in ["0", "1", "-5", "0.5", "1e+21", "9007199254740991", "1.5e-7"] {
            assert!(is_exact_number_literal(literal), "{literal}");
        }
    }

    #[test]
    fn a_bound_is_inexact_when_the_number_text_differs_or_is_not_finite() {
        for literal in [
            "9007199254740993",
            "0.1000000000000000055511151231257827",
            "1.0",
            "1e5",
            "+1",
            "0x10",
            "1e999",
            "-0",
            "",
            " 1",
            "Infinity",
        ] {
            assert!(!is_exact_number_literal(literal), "{literal:?}");
        }
    }

    #[test]
    fn only_uuid_and_date_time_are_string_formats() {
        assert_eq!(string_format("uuid"), Some(StringFormat::Uuid));
        assert_eq!(string_format("date-time"), Some(StringFormat::DateTime));
        assert_eq!(string_format("UUID"), None);
        assert_eq!(string_format("date"), None);
    }

    #[test]
    fn a_string_takes_its_length_checks_with_their_messages() {
        let planned = plan_scalar(
            r#"{"kind":"scalar","type":"string","refinements":{"minLength":1,"maxLength":3}}"#,
        );

        assert_eq!(planned.refusals, []);
        assert_eq!(
            scalar_checks(&planned),
            [
                ScalarCheck::MinLength {
                    limit: 1,
                    message: "Expected at least 1 character.".to_owned()
                },
                ScalarCheck::MaxLength {
                    limit: 3,
                    message: "Expected at most 3 characters.".to_owned()
                },
            ]
        );
    }

    #[test]
    fn a_length_on_an_integer_is_refused_where_it_is_written() {
        let planned =
            plan_scalar(r#"{"kind":"scalar","type":"integer","refinements":{"minLength":1}}"#);

        assert_eq!(codes(&planned), ["scalar.length.misplaced"]);
        assert_eq!(
            planned.refusals[0].member.as_deref(),
            Some("/schemas/Task/refinements")
        );
        assert_eq!(
            planned.refusals[0].message,
            "A length bound on a integer at /schemas/Task/refinements."
        );
        assert_eq!(scalar_checks(&planned), []);
    }

    #[test]
    fn a_pattern_keeps_its_normalised_form_and_its_written_source_in_the_message() {
        let planned = plan_scalar(
            r#"{"kind":"scalar","type":"string","refinements":{"pattern":{"source":"^a\\d$","normalized":"^a[0-9]$"}}}"#,
        );

        assert_eq!(
            scalar_checks(&planned),
            [ScalarCheck::Pattern {
                normalized: "^a[0-9]$".to_owned(),
                message: "Expected a value matching ^a\\d$.".to_owned()
            }]
        );
    }

    #[test]
    fn a_pattern_on_a_boolean_is_refused() {
        let planned = plan_scalar(
            r#"{"kind":"scalar","type":"boolean","refinements":{"pattern":{"source":"a","normalized":"a"}}}"#,
        );

        assert_eq!(codes(&planned), ["scalar.pattern.misplaced"]);
        assert_eq!(
            planned.refusals[0].member.as_deref(),
            Some("/schemas/Task/refinements/pattern")
        );
    }

    #[test]
    fn a_format_comes_before_the_other_checks() {
        let planned = plan_scalar(
            r#"{"kind":"scalar","type":"string","format":"uuid","refinements":{"maxLength":36}}"#,
        );
        let rules: Vec<_> = scalar_checks(&planned)
            .iter()
            .map(ScalarCheck::rule)
            .collect();

        assert_eq!(rules, ["format", "maxLength"]);
    }

    #[test]
    fn a_format_the_plan_does_not_know_refuses_the_scalar() {
        let planned = plan_scalar(
            r#"{"kind":"scalar","type":"integer","format":"uuid","refinements":{"minimum":"1"}}"#,
        );

        assert_eq!(codes(&planned), ["scalar.format.unsupported"]);
        assert_eq!(planned.plan, TypePlan::Refused);
    }

    #[test]
    fn bounds_keep_the_order_minimum_maximum_exclusive_minimum_exclusive_maximum() {
        let planned = plan_scalar(
            r#"{"kind":"scalar","type":"number","refinements":{"exclusiveMaximum":"9","exclusiveMinimum":"1","maximum":"8","minimum":"2"}}"#,
        );
        let rules: Vec<_> = scalar_checks(&planned)
            .iter()
            .map(ScalarCheck::rule)
            .collect();

        assert_eq!(
            rules,
            ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"]
        );
    }

    #[test]
    fn a_bound_a_javascript_number_cannot_hold_is_refused_at_its_rule() {
        let planned = plan_scalar(
            r#"{"kind":"scalar","type":"integer","refinements":{"minimum":"1","maximum":"9007199254740993"}}"#,
        );

        assert_eq!(codes(&planned), ["scalar.bound.inexact.unsupported"]);
        assert_eq!(
            planned.refusals[0].member.as_deref(),
            Some("/schemas/Task/refinements/maximum")
        );
        assert_eq!(
            scalar_checks(&planned),
            [ScalarCheck::Minimum {
                literal: "1".to_owned()
            }]
        );
    }

    #[test]
    fn a_bound_on_a_string_is_refused_as_misplaced() {
        let planned =
            plan_scalar(r#"{"kind":"scalar","type":"string","refinements":{"minimum":"1"}}"#);

        assert_eq!(codes(&planned), ["scalar.bound.misplaced"]);
    }

    #[test]
    fn an_integer_step_checks_the_exact_integer_step() {
        for (literal, integer_step) in [
            ("0.07", "7"),
            ("0.00001", "1"),
            ("0.0000001", "1"),
            ("2.5", "5"),
            ("5", "5"),
        ] {
            let planned = plan_scalar(&format!(
                r#"{{"kind":"scalar","type":"integer","refinements":{{"multipleOf":"{literal}"}}}}"#
            ));

            assert_eq!(planned.refusals, [], "{literal}");
            assert_eq!(
                scalar_checks(&planned),
                [ScalarCheck::MultipleOf {
                    literal: literal.to_owned(),
                    integer_step: integer_step.to_owned(),
                    message: format!("Expected a multiple of {literal}.")
                }],
                "{literal}"
            );
        }
    }

    #[test]
    fn a_step_on_a_number_is_refused_by_name_as_the_compiler_refuses_it() {
        let planned =
            plan_scalar(r#"{"kind":"scalar","type":"number","refinements":{"multipleOf":"0.5"}}"#);

        assert_eq!(codes(&planned), ["scalar.multipleOf.misplaced"]);
    }

    #[test]
    fn a_zero_step_is_refused_by_name() {
        let planned =
            plan_scalar(r#"{"kind":"scalar","type":"integer","refinements":{"multipleOf":"0"}}"#);

        assert_eq!(codes(&planned), ["scalar.multipleOf.notPositive"]);
    }

    #[test]
    fn a_named_format_and_a_json_text_field_are_refused_before_the_checks() {
        let planned = plan_scalar(
            r#"{"kind":"scalar","type":"string","scalar":"Money","content":{"media":"application/json","schema":{"kind":"scalar","type":"string","refinements":{}}},"refinements":{}}"#,
        );

        assert_eq!(
            codes(&planned),
            ["scalar.named.unsupported", "scalar.content.unsupported"]
        );
    }
}
