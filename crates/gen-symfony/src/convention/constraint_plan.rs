//! The Symfony Validator constraints of one schema member, for the app's own `validate()` calls
//! (`SchemaConstraints.php`). A rule gets the constraint whose meaning is the contract's:
//! `NotNull` on a required member that is not nullable, `Valid` on a member that holds objects,
//! `Length` (in code points), `Count`, one comparison per bound, `DivisibleBy` for the integer
//! step, `All` for list items, and `Regex` with the boundary's modifiers for the rules mode,
//! beside `NotEqualTo('')` when the pattern refuses the empty string `Regex` skips. Left out:
//! the `uuid` format, enums and `date-time` (their PHP types hold them, so a length or pattern
//! on a `date-time` member is left out too), opaque values, and a member both optional and
//! nullable. A rule no constraint can write is never refused: it is listed in `left_out`.

use regress::Regex;
use seampact_diagnostics::InternalError;
use seampact_family_php::pcre_pattern_of;
use seampact_ir::{
    ArrayTypeUse, KnownTypeUseRef, Property, Refinements, ScalarType, ScalarTypeUse, TypeUse,
};
use seampact_plan::server_forms::{FORMAT_DATE_TIME, integer_step_of, is_nonzero_decimal};
use seampact_plan::target_options::RulesMode;
use seampact_target::TargetFailure;

use crate::convention::input_plan::{CONSISTENT_PATTERN_MODIFIERS, NATIVE_PATTERN_MODIFIERS};
use crate::convention::number_bounds::{declared_bounds, is_decimal};

/// The constraint that holds the objects of a member, which cannot sit inside `All`.
const VALID: &str = "Valid";

/// The value of one named argument of a constraint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConstraintArgument {
    /// An integer: a length, a count, an integer step.
    Integer(i64),
    /// A decimal literal as the IR writes it.
    Decimal(String),
    /// A delimited pattern, or the empty text.
    Text(String),
    /// The constraints each item of a list takes.
    Items(Vec<ConstraintPlan>),
}

/// One constraint with its named arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConstraintPlan {
    /// The constraint's short name.
    pub name: &'static str,
    /// Its named arguments, in order.
    pub arguments: Vec<(&'static str, ConstraintArgument)>,
}

impl ConstraintPlan {
    fn bare(name: &'static str) -> Self {
        Self {
            name,
            arguments: Vec::new(),
        }
    }

    fn with(name: &'static str, argument: &'static str, value: ConstraintArgument) -> Self {
        Self {
            name,
            arguments: vec![(argument, value)],
        }
    }
}

/// The constraints of a member and the rules no constraint can write.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct MemberConstraints {
    /// The constraints, in order.
    pub constraints: Vec<ConstraintPlan>,
    /// Each rule left out, as the class's comment words it.
    pub left_out: Vec<String>,
}

/// The constraints of `property` under `rules`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an integer step that passes the decimal check and does not
/// reduce.
pub(crate) fn member_constraints(
    property: &Property,
    rules: RulesMode,
) -> Result<MemberConstraints, TargetFailure> {
    let mut member = MemberConstraints::default();

    if property.optional && property.nullable {
        return Ok(member);
    }

    let not_null = !property.optional && !property.nullable;

    member.constraints = constraints(&property.r#type, not_null, rules, &mut member.left_out)?;

    Ok(member)
}

fn constraints(
    type_use: &TypeUse,
    not_null: bool,
    rules: RulesMode,
    left_out: &mut Vec<String>,
) -> Result<Vec<ConstraintPlan>, TargetFailure> {
    let known = known_use(type_use)?;

    if matches!(known, KnownTypeUseRef::Opaque(_)) {
        return Ok(Vec::new());
    }

    let mut planned = Vec::new();

    if not_null && !is_nullable(&known) {
        planned.push(ConstraintPlan::bare("NotNull"));
    }

    if holds_objects(&known)? {
        planned.push(ConstraintPlan::bare(VALID));
    }

    match known {
        KnownTypeUseRef::Scalar(scalar) if scalar.r#type == ScalarType::String => {
            if scalar.format.as_deref() == Some(FORMAT_DATE_TIME) {
                leave_out_date_time_string_rules(&scalar.refinements, left_out);
            } else {
                planned.extend(string_rules(&scalar.refinements, rules, left_out));
            }
        }
        KnownTypeUseRef::Scalar(scalar) if is_number(scalar) => {
            planned.extend(number_rules(scalar, left_out)?);
        }
        KnownTypeUseRef::Array(array) => planned.extend(list_rules(array, rules, left_out)?),
        KnownTypeUseRef::Scalar(_)
        | KnownTypeUseRef::Enum(_)
        | KnownTypeUseRef::Ref(_)
        | KnownTypeUseRef::Opaque(_)
        | KnownTypeUseRef::File(_) => {}
    }

    Ok(planned)
}

fn known_use(type_use: &TypeUse) -> Result<KnownTypeUseRef<'_>, TargetFailure> {
    KnownTypeUseRef::try_from(type_use).map_err(|_| {
        InternalError::new(format!(
            "The {} type use was kept but has no constraint.",
            type_use.tag()
        ))
        .into()
    })
}

fn is_number(scalar: &ScalarTypeUse) -> bool {
    matches!(scalar.r#type, ScalarType::Integer | ScalarType::Number)
}

fn is_nullable(known: &KnownTypeUseRef<'_>) -> bool {
    let nullable = match known {
        KnownTypeUseRef::Scalar(scalar) => scalar.nullable,
        KnownTypeUseRef::Enum(enum_use) => enum_use.nullable,
        KnownTypeUseRef::Ref(reference) => reference.nullable,
        KnownTypeUseRef::Array(array) => array.nullable,
        KnownTypeUseRef::Opaque(opaque) => opaque.nullable,
        KnownTypeUseRef::File(_) => None,
    };

    nullable == Some(true)
}

// `Valid` cannot sit inside `All`; on the member, it walks nested lists to every object they hold.
fn holds_objects(known: &KnownTypeUseRef<'_>) -> Result<bool, TargetFailure> {
    match known {
        KnownTypeUseRef::Ref(_) => Ok(true),
        KnownTypeUseRef::Array(array) => holds_objects(&known_use(&array.items)?),
        KnownTypeUseRef::Scalar(_)
        | KnownTypeUseRef::Enum(_)
        | KnownTypeUseRef::Opaque(_)
        | KnownTypeUseRef::File(_) => Ok(false),
    }
}

// `Length` and `Regex` raise a type violation on the `DateTimeImmutable` of a `date-time` member.
fn leave_out_date_time_string_rules(refinements: &Refinements, left_out: &mut Vec<String>) {
    let mut declared = Vec::new();

    if refinements.min_length.is_some() {
        declared.push("minLength");
    }

    if refinements.max_length.is_some() {
        declared.push("maxLength");
    }

    if refinements.pattern.is_some() {
        declared.push("pattern");
    }

    if !declared.is_empty() {
        left_out.push(format!(
            "its {}, which a `DateTimeImmutable` value does not hold",
            declared.join(" and ")
        ));
    }
}

fn string_rules(
    refinements: &Refinements,
    rules: RulesMode,
    left_out: &mut Vec<String>,
) -> Vec<ConstraintPlan> {
    let mut planned = Vec::new();
    let mut length = Vec::new();

    if let Some(minimum) = refinements.min_length {
        length.push(("min", ConstraintArgument::Integer(minimum)));
    }

    if let Some(maximum) = refinements.max_length {
        length.push(("max", ConstraintArgument::Integer(maximum)));
    }

    if !length.is_empty() {
        planned.push(ConstraintPlan {
            name: "Length",
            arguments: length,
        });
    }

    let Some(declared) = &refinements.pattern else {
        return planned;
    };
    let modifiers = if rules == RulesMode::Native {
        NATIVE_PATTERN_MODIFIERS
    } else {
        CONSISTENT_PATTERN_MODIFIERS
    };
    let Some(pattern) = pcre_pattern_of(&declared.normalized, modifiers) else {
        left_out.push("its pattern, which holds every PCRE delimiter".to_owned());

        return planned;
    };

    planned.push(ConstraintPlan::with(
        "Regex",
        "pattern",
        ConstraintArgument::Text(pattern),
    ));

    // `Regex` skips "", which the contract checks against the pattern as the boundary does.
    if pattern_refuses_empty_string(&declared.normalized) && refinements.min_length.unwrap_or(0) < 1
    {
        planned.push(ConstraintPlan::with(
            "NotEqualTo",
            "value",
            ConstraintArgument::Text(String::new()),
        ));
    }

    planned
}

/// Whether the pattern, read as the boundary reads it, does not match the empty string; a
/// pattern that does not compile is not read as refusing it.
fn pattern_refuses_empty_string(normalized: &str) -> bool {
    Regex::with_flags(normalized, "u").is_ok_and(|compiled| compiled.find("").is_none())
}

fn number_rules(
    scalar: &ScalarTypeUse,
    left_out: &mut Vec<String>,
) -> Result<Vec<ConstraintPlan>, TargetFailure> {
    let mut planned = Vec::new();

    for (bound, decimal) in declared_bounds(&scalar.refinements) {
        if !is_decimal(decimal) {
            left_out.push(format!(
                "its {} '{decimal}', which is not a decimal number",
                bound.contract_rule()
            ));

            continue;
        }

        planned.push(ConstraintPlan::with(
            bound.constraint(),
            "value",
            ConstraintArgument::Decimal(decimal.to_owned()),
        ));
    }

    let Some(step) = &scalar.refinements.multiple_of else {
        return Ok(planned);
    };
    let step = step.as_str();
    let integer_step = if scalar.r#type == ScalarType::Integer && is_nonzero_decimal(step) {
        integer_step_of(step)?
    } else {
        None
    };

    match integer_step {
        Some(integer_step) => planned.push(ConstraintPlan::with(
            "DivisibleBy",
            "value",
            ConstraintArgument::Integer(integer_step),
        )),
        None => left_out.push(format!(
            "its multipleOf {step}, which is no integer step within the PHP `int` range"
        )),
    }

    Ok(planned)
}

fn list_rules(
    array: &ArrayTypeUse,
    rules: RulesMode,
    left_out: &mut Vec<String>,
) -> Result<Vec<ConstraintPlan>, TargetFailure> {
    let mut planned = Vec::new();
    let mut count = Vec::new();

    if let Some(minimum) = array.min_items {
        count.push(("min", ConstraintArgument::Integer(minimum)));
    }

    if let Some(maximum) = array.max_items {
        count.push(("max", ConstraintArgument::Integer(maximum)));
    }

    if !count.is_empty() {
        planned.push(ConstraintPlan {
            name: "Count",
            arguments: count,
        });
    }

    let item_constraints: Vec<ConstraintPlan> = constraints(&array.items, true, rules, left_out)?
        .into_iter()
        .filter(|constraint| constraint.name != VALID)
        .collect();

    if !item_constraints.is_empty() {
        planned.push(ConstraintPlan::with(
            "All",
            "constraints",
            ConstraintArgument::Items(item_constraints),
        ));
    }

    Ok(planned)
}
