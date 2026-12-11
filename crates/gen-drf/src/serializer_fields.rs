//! The DRF field a serializer builds for a contract type use. The generated type layer has
//! already checked and converted every type, so a format or an enum is a typed field that keeps
//! the converted value, and a string is the runtime text field: never trimmed, it runs every rule
//! on an empty string too. Under `rules: native` a value rule becomes DRF's own argument where
//! DRF has one (`min_length`, `max_length`, `min_value`, `max_value`); a rule DRF has no
//! argument for (exclusive bounds, `multipleOf`, any rule on a formatted use) is refused at
//! generate until a later release checks it. Under `seampact-consistent` every value rule is a
//! generated validator. A `pattern` is always the framework-free pattern check on the IR's
//! normalised pattern, never DRF's `RegexField`.

use seampact_code_model::{Argument, CallSplit, Expression};
use seampact_diagnostics::InternalError;
use seampact_family_python::{ApiNames, RulesMode, number_literal};
use seampact_ir::{
    ArrayTypeUse, DecimalLiteral, EnumTypeUse, KnownTypeUseRef, Refinements, ScalarType,
    ScalarTypeUse, TypeUse as IrTypeUse,
};
use seampact_plan::server_forms::Delivery;
use seampact_target::{IrLocation, TargetFailure};

use crate::module_parts::ModuleParts;
use crate::python_types::{format_type, use_nullable};

const SERIALIZERS_MODULE: &str = "rest_framework.serializers";
const SERIALIZERS_ALIAS: &str = "_serializers";
const RUNTIME_MODULE: &str = "seampact.drf.runtime";
const RUNTIME_ALIAS: &str = "_drf_runtime";
const SCHEMAS_MODULE: &str = ".schemas";
const SCHEMAS_ALIAS: &str = "_schemas";
const SERIALIZER_SUFFIX: &str = "Serializer";
const RULE_KEYS: [&str; 7] = [
    "minLength",
    "maxLength",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "multipleOf",
];

// The rules of a number that DRF's own arguments (`min_value`, `max_value`) do not cover.
const NUMBER_RULES_DRF_LEAVES: [&str; 3] = ["exclusiveMinimum", "exclusiveMaximum", "multipleOf"];
const DIGITS: &str = "0123456789";

/// How a bound of an integer use rounds to the whole number inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rounding {
    Ceiling,
    Floor,
}

/// The serializer class of the object schema `schema_id`, when the names hold its class.
pub(crate) fn schema_serializer(names: &ApiNames, schema_id: &str) -> Option<String> {
    names
        .schema_classes
        .get(schema_id)
        .map(|name| format!("{name}{SERIALIZER_SUFFIX}"))
}

/// Builds the field of each type use under one `rules` mode.
pub(crate) struct SerializerFields<'run> {
    names: &'run ApiNames,
    rules: RulesMode,
    runtime: String,
}

impl<'run> SerializerFields<'run> {
    /// Fields of the module `parts`, which imports the DRF runtime once.
    pub(crate) fn new(
        parts: &mut ModuleParts<'_>,
        names: &'run ApiNames,
        rules: RulesMode,
    ) -> Self {
        Self {
            names,
            rules,
            runtime: parts.imported(RUNTIME_MODULE, RUNTIME_ALIAS),
        }
    }

    /// The field of a member or a parameter: `required` unless optional, `allow_null` when null
    /// is allowed.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a bound that is not a decimal.
    pub(crate) fn field(
        &self,
        parts: &mut ModuleParts<'_>,
        type_use: &IrTypeUse,
        presence: Presence,
        at: &IrLocation,
    ) -> Result<Expression, TargetFailure> {
        let mut arguments: Vec<Argument> = Vec::new();

        if !presence.required {
            arguments.push(keyword("required", Expression::Boolean(false)));
        }

        if presence.nullable || use_nullable(type_use) {
            arguments.push(keyword("allow_null", Expression::Boolean(true)));
        }

        self.field_of(parts, type_use, arguments, at)
    }

    fn field_of(
        &self,
        parts: &mut ModuleParts<'_>,
        type_use: &IrTypeUse,
        presence: Vec<Argument>,
        at: &IrLocation,
    ) -> Result<Expression, TargetFailure> {
        let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
            return Ok(Self::unwritten_kind(parts, type_use.tag(), presence, at));
        };

        match known {
            KnownTypeUseRef::Scalar(scalar) => self.scalar(parts, scalar, presence, at),
            KnownTypeUseRef::Enum(enumeration) => {
                Ok(self.enumeration(parts, enumeration, presence, at))
            }
            KnownTypeUseRef::Ref(reference) => {
                let Some(serializer) = schema_serializer(self.names, reference.schema.as_str())
                else {
                    parts.refusals.inconsistent(
                        "schema.ref.missing",
                        &format!("No object schema '{}'", reference.schema),
                        at,
                    );

                    return Ok(serializers_call(parts, "JSONField", presence));
                };

                Ok(call(&serializer, presence))
            }
            KnownTypeUseRef::Array(array) => self.array(parts, array, presence, at),
            KnownTypeUseRef::Opaque(_) => Ok(serializers_call(parts, "JSONField", presence)),
            KnownTypeUseRef::File(_) => {
                Ok(Self::unwritten_kind(parts, type_use.tag(), presence, at))
            }
        }
    }

    fn unwritten_kind(
        parts: &mut ModuleParts<'_>,
        kind: &str,
        presence: Vec<Argument>,
        at: &IrLocation,
    ) -> Expression {
        parts.refusals.waiting(
            &format!("type.{kind}"),
            &format!("A type use of kind '{kind}'"),
            at,
            Delivery::Consumer,
        );

        let serializers = parts.imported(SERIALIZERS_MODULE, SERIALIZERS_ALIAS);

        call(&format!("{serializers}.JSONField"), presence)
    }

    fn enumeration(
        &self,
        parts: &mut ModuleParts<'_>,
        enumeration: &EnumTypeUse,
        presence: Vec<Argument>,
        at: &IrLocation,
    ) -> Expression {
        let name = self.names.enum_classes.get(enumeration.r#enum.as_str());

        if name.is_none() || enumeration.narrowed_to.is_some() {
            parts.refusals.waiting(
                "enum.narrowed",
                "An enum narrowed at its use",
                at,
                Delivery::Consumer,
            );
        }

        let enum_type = match name {
            Some(name) => format!("{}.{name}", parts.imported(SCHEMAS_MODULE, SCHEMAS_ALIAS)),
            None => "str".to_owned(),
        };
        let mut arguments = vec![Argument::positional(Expression::Name(enum_type))];

        arguments.extend(presence);

        call(&format!("{}.TypedValueField", self.runtime), arguments)
    }

    fn array(
        &self,
        parts: &mut ModuleParts<'_>,
        array: &ArrayTypeUse,
        presence: Vec<Argument>,
        at: &IrLocation,
    ) -> Result<Expression, TargetFailure> {
        let child_presence = if use_nullable(&array.items) {
            vec![keyword("allow_null", Expression::Boolean(true))]
        } else {
            Vec::new()
        };
        let child = self.field_of(parts, &array.items, child_presence, at)?;
        let mut arguments = vec![keyword("child", child)];

        arguments.extend(presence);
        // The array's own length rules under `seampact-consistent` land in a list nothing reads.
        arguments.extend(self.lengths(array.min_items, array.max_items, &mut Vec::new()));

        Ok(serializers_call(parts, "ListField", arguments))
    }

    fn scalar(
        &self,
        parts: &mut ModuleParts<'_>,
        scalar: &ScalarTypeUse,
        presence: Vec<Argument>,
        at: &IrLocation,
    ) -> Result<Expression, TargetFailure> {
        if let ScalarType::Unknown(unknown) = &scalar.r#type {
            parts
                .refusals
                .unknown_value(&at.below(&["type"]), unknown.as_str());

            return Ok(serializers_call(parts, "JSONField", presence));
        }

        let refinements = &scalar.refinements;
        let mut validators = self.pattern(refinements);
        let formatted = scalar.format.as_deref().and_then(format_type);

        if let (Some(format), None) = (&scalar.format, formatted) {
            parts.refusals.waiting(
                &format!("format.{format}"),
                &format!("The format '{format}'"),
                at,
                Delivery::Consumer,
            );
        }

        if let Some(converted) = formatted {
            let module = parts.imported(converted.module, converted.alias);
            let value_type = format!("{module}.{}", converted.type_name);
            // A typed field has no bound argument of its own, so every bound is a validator.
            let format = scalar.format.as_deref().unwrap_or_default();

            self.refuse_unchecked_under_native(
                parts,
                refinements,
                &RULE_KEYS,
                &format!("a '{format}' use"),
                at,
            );
            validators.extend(self.length_validators(refinements));
            validators.extend(number_validators(
                &self.runtime,
                refinements,
                RulesMode::SeampactConsistent,
            ));

            let mut arguments = vec![Argument::positional(Expression::Name(value_type))];

            arguments.extend(presence);
            arguments.extend(validators_argument(validators));

            return Ok(call(
                &format!("{}.TypedValueField", self.runtime),
                arguments,
            ));
        }

        match &scalar.r#type {
            ScalarType::String | ScalarType::Unknown(_) => {
                let mut arguments = presence;

                arguments.extend(self.lengths(
                    refinements.min_length,
                    refinements.max_length,
                    &mut validators,
                ));
                arguments.extend(validators_argument(validators));

                Ok(call(
                    &format!("{}.ContractTextField", self.runtime),
                    arguments,
                ))
            }
            ScalarType::Boolean => Ok(serializers_call(parts, "BooleanField", presence)),
            ScalarType::Integer | ScalarType::Number => {
                self.number(parts, scalar, presence, validators, at)
            }
        }
    }

    fn number(
        &self,
        parts: &mut ModuleParts<'_>,
        scalar: &ScalarTypeUse,
        presence: Vec<Argument>,
        mut validators: Vec<Expression>,
        at: &IrLocation,
    ) -> Result<Expression, TargetFailure> {
        let refinements = &scalar.refinements;
        let mut arguments = presence;

        if self.rules == RulesMode::Native {
            self.refuse_unchecked_under_native(
                parts,
                refinements,
                &NUMBER_RULES_DRF_LEAVES,
                &format!("a '{}' use", scalar_word(&scalar.r#type)),
                at,
            );
            arguments.extend(native_bounds(refinements, &scalar.r#type)?);
        }

        validators.extend(number_validators(&self.runtime, refinements, self.rules));
        arguments.extend(validators_argument(validators));

        let field = if scalar.r#type == ScalarType::Integer {
            "IntegerField"
        } else {
            "FloatField"
        };

        Ok(serializers_call(parts, field, arguments))
    }

    // DRF's own length arguments under `native`; otherwise the generated validator joins
    // `validators`.
    fn lengths(
        &self,
        minimum: Option<i64>,
        maximum: Option<i64>,
        validators: &mut Vec<Expression>,
    ) -> Vec<Argument> {
        if self.rules == RulesMode::Native {
            return [("min_length", minimum), ("max_length", maximum)]
                .into_iter()
                .filter_map(|(key, value)| Some(keyword(key, Expression::Integer(value?))))
                .collect();
        }

        validators.extend(length_validator(&self.runtime, minimum, maximum));

        Vec::new()
    }

    // Under `native`, the rules DRF has no argument for on this field are refused until the
    // release that runs the DRF steps checks them, never left to fail at request time.
    fn refuse_unchecked_under_native(
        &self,
        parts: &mut ModuleParts<'_>,
        refinements: &Refinements,
        keys: &[&str],
        used_as: &str,
        at: &IrLocation,
    ) {
        if self.rules != RulesMode::Native {
            return;
        }

        for (key, present) in rule_presence(refinements) {
            if present && keys.contains(&key) {
                parts.refusals.add(
                    &format!("rule.{key}.unsupported"),
                    format!(
                        "The rule '{key}' on {used_as} has no DRF check under `rules: native` in this release."
                    ),
                    "Remove the rule from this use until a later seampact-drf release checks it.",
                    &at.below(&["refinements", key]),
                );
            }
        }
    }

    fn length_validators(&self, refinements: &Refinements) -> Vec<Expression> {
        length_validator(
            &self.runtime,
            refinements.min_length,
            refinements.max_length,
        )
    }

    fn pattern(&self, refinements: &Refinements) -> Vec<Expression> {
        let Some(pattern) = &refinements.pattern else {
            return Vec::new();
        };

        vec![call(
            &format!("{}.pattern", self.runtime),
            vec![Argument::positional(Expression::StringLiteral(
                pattern.normalized.clone(),
            ))],
        )]
    }
}

/// Whether a member or parameter must be present, and whether null is allowed there.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Presence {
    pub(crate) required: bool,
    pub(crate) nullable: bool,
}

// A call of DRF's `serializers` module, which a field imports once it needs it.
fn serializers_call(
    parts: &mut ModuleParts<'_>,
    callee: &str,
    arguments: Vec<Argument>,
) -> Expression {
    let serializers = parts.imported(SERIALIZERS_MODULE, SERIALIZERS_ALIAS);

    call(&format!("{serializers}.{callee}"), arguments)
}

// A call whose arguments one per line when it does not fit, as `ruff format` keeps it.
fn call(callee: &str, arguments: Vec<Argument>) -> Expression {
    Expression::SplitCall {
        callee: Box::new(Expression::Name(callee.to_owned())),
        arguments,
        split: CallSplit::Explode,
    }
}

fn keyword(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}

fn scalar_word(scalar: &ScalarType) -> &str {
    match scalar {
        ScalarType::Integer => "integer",
        ScalarType::Number => "number",
        ScalarType::Boolean => "boolean",
        ScalarType::String => "string",
        ScalarType::Unknown(unknown) => unknown.as_str(),
    }
}

// The bounds DRF does not check itself (all of them under `seampact-consistent`), and
// `multipleOf`.
fn number_validators(
    runtime: &str,
    refinements: &Refinements,
    rules: RulesMode,
) -> Vec<Expression> {
    let inclusive = rules == RulesMode::SeampactConsistent;
    let bounds: Vec<(&str, &DecimalLiteral)> = [
        (
            "minimum",
            refinements.minimum.as_ref().filter(|_| inclusive),
        ),
        (
            "maximum",
            refinements.maximum.as_ref().filter(|_| inclusive),
        ),
        ("exclusive_minimum", refinements.exclusive_minimum.as_ref()),
        ("exclusive_maximum", refinements.exclusive_maximum.as_ref()),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key, value?)))
    .collect();
    let mut validators: Vec<Expression> = Vec::new();

    if !bounds.is_empty() {
        validators.push(call(
            &format!("{runtime}.bounds"),
            bounds
                .into_iter()
                .map(|(key, value)| {
                    keyword(key, Expression::StringLiteral(value.as_str().to_owned()))
                })
                .collect(),
        ));
    }

    if let Some(step) = &refinements.multiple_of {
        validators.push(call(
            &format!("{runtime}.multiple_of"),
            vec![Argument::positional(Expression::StringLiteral(
                step.as_str().to_owned(),
            ))],
        ));
    }

    validators
}

// Each value rule by its contract key, and whether the use carries it.
fn rule_presence(refinements: &Refinements) -> [(&'static str, bool); 7] {
    [
        ("minLength", refinements.min_length.is_some()),
        ("maxLength", refinements.max_length.is_some()),
        ("minimum", refinements.minimum.is_some()),
        ("maximum", refinements.maximum.is_some()),
        ("exclusiveMinimum", refinements.exclusive_minimum.is_some()),
        ("exclusiveMaximum", refinements.exclusive_maximum.is_some()),
        ("multipleOf", refinements.multiple_of.is_some()),
    ]
}

fn length_validator(runtime: &str, minimum: Option<i64>, maximum: Option<i64>) -> Vec<Expression> {
    let arguments: Vec<Argument> = [("min_length", minimum), ("max_length", maximum)]
        .into_iter()
        .filter_map(|(key, value)| Some(keyword(key, Expression::Integer(value?))))
        .collect();

    if arguments.is_empty() {
        return Vec::new();
    }

    vec![call(&format!("{runtime}.length"), arguments)]
}

fn native_bounds(
    refinements: &Refinements,
    scalar: &ScalarType,
) -> Result<Vec<Argument>, TargetFailure> {
    let bounds = [
        ("min_value", &refinements.minimum, Rounding::Ceiling),
        ("max_value", &refinements.maximum, Rounding::Floor),
    ];
    let mut arguments = Vec::new();

    for (key, value, rounding) in bounds {
        if let Some(value) = value {
            arguments.push(keyword(
                key,
                Expression::Number(bound_literal(value.as_str(), scalar, rounding)?),
            ));
        }
    }

    Ok(arguments)
}

// An integer use's fractional bound is the nearest whole number inside it: `minimum: 1.5`
// admits 2 and above.
fn bound_literal(
    value: &str,
    scalar: &ScalarType,
    rounding: Rounding,
) -> Result<String, InternalError> {
    if *scalar != ScalarType::Integer {
        return number_literal(value, scalar);
    }

    let (sign, unsigned) = value
        .strip_prefix('-')
        .map_or(("", value), |rest| ("-", rest));
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));

    if whole.is_empty()
        || !whole.chars().all(|digit| digit.is_ascii_digit())
        || !fraction.chars().all(|digit| digit.is_ascii_digit())
    {
        return Err(InternalError::new(format!(
            "the decimal literal '{value}' is not a number"
        )));
    }

    let trimmed = whole.trim_start_matches('0');
    let whole = if trimmed.is_empty() { "0" } else { trimmed };
    let has_fraction = fraction.chars().any(|digit| digit != '0');
    let negative = sign == "-";
    let moves_away_from_zero = match rounding {
        Rounding::Ceiling => !negative,
        Rounding::Floor => negative,
    };

    if has_fraction && moves_away_from_zero {
        return Ok(format!("{sign}{}", incremented(whole)));
    }

    Ok(format!("{sign}{whole}"))
}

// The decimal digit text `digits` plus one.
fn incremented(digits: &str) -> String {
    let mut written: Vec<char> = Vec::with_capacity(digits.len() + 1);
    let mut carried = true;

    for digit in digits.chars().rev() {
        if !carried {
            written.push(digit);

            continue;
        }

        let next = DIGITS.chars().skip_while(|known| *known != digit).nth(1);

        carried = next.is_none();
        written.push(next.unwrap_or('0'));
    }

    if carried {
        written.push('1');
    }

    written.iter().rev().collect()
}

fn validators_argument(validators: Vec<Expression>) -> Option<Argument> {
    if validators.is_empty() {
        return None;
    }

    Some(keyword("validators", Expression::List(validators)))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each expected text is what `format(Decimal(literal).to_integral_value(rounding), "f")` prints.
    #[test]
    fn an_integer_bound_rounds_to_the_whole_number_inside_it() {
        let cases = [
            ("1.5", Rounding::Ceiling, "2"),
            ("1.5", Rounding::Floor, "1"),
            ("-1.5", Rounding::Ceiling, "-1"),
            ("-1.5", Rounding::Floor, "-2"),
            ("1.0", Rounding::Ceiling, "1"),
            ("9.5", Rounding::Ceiling, "10"),
            ("99.1", Rounding::Ceiling, "100"),
            ("7", Rounding::Floor, "7"),
        ];

        for (literal, rounding, expected) in cases {
            assert_eq!(
                bound_literal(literal, &ScalarType::Integer, rounding)
                    .ok()
                    .as_deref(),
                Some(expected),
                "literal {literal} rounded {rounding:?}"
            );
        }
    }
}
