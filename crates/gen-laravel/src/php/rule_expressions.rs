//! The rule plan as PHP: `new TypeRule(...)` with its runtime constants, Laravel's own rules as
//! `var_export` strings, and the arrays that hold them (`MemberRules.php`, `FormRequests.php`).

use seampact_code_model::{Argument, ArrayEntry, ArrayLayout, Expression, PhpClassFile};
use seampact_target::TargetFailure;

use crate::convention::{
    BlankStrings, FormatKind, GeneratedRule, JsonType, Nullability, NumberBound, Position,
    Presence, RulePlan, RuleSpec,
};
use crate::php::names::LaravelNames;
use crate::php::syntax::{dumped, exported, instance, static_member, variable};

const INPUT_PARAMETER: &str = "input";
const MAX_SMALL_INTEGER_DIGITS: usize = 18;

/// The `contractRules()` array: each rule key and its rules, one per line.
pub(super) fn rules_array(
    plan: &RulePlan,
    file: &mut PhpClassFile,
    names: &LaravelNames,
) -> Result<Expression, TargetFailure> {
    let mut entries = Vec::with_capacity(plan.rules.len());

    for (key, specs) in &plan.rules {
        let mut rules = Vec::with_capacity(specs.len());

        for spec in specs {
            rules.push(ArrayEntry::listed(rule_expression(spec, file, names)?));
        }

        entries.push(ArrayEntry::keyed(
            exported(key),
            Expression::Array {
                layout: ArrayLayout::OnePerLine,
                entries: rules,
            },
        ));
    }

    Ok(Expression::Array {
        layout: ArrayLayout::OnePerLine,
        entries,
    })
}

/// The `NATIVE_RULE_NAMES` array, as the dumper writes it.
pub(super) fn native_names_array(plan: &RulePlan) -> Expression {
    let entries = plan
        .native_names
        .iter()
        .map(|(key, names)| {
            let named = names
                .iter()
                .map(|(laravel_name, contract_rule)| {
                    ArrayEntry::keyed(dumped(laravel_name), dumped(contract_rule))
                })
                .collect();

            ArrayEntry::keyed(
                dumped(key),
                Expression::Array {
                    layout: ArrayLayout::Wrapped,
                    entries: named,
                },
            )
        })
        .collect();

    Expression::Array {
        layout: ArrayLayout::Wrapped,
        entries,
    }
}

fn rule_expression(
    spec: &RuleSpec,
    file: &mut PhpClassFile,
    names: &LaravelNames,
) -> Result<Expression, TargetFailure> {
    match spec {
        RuleSpec::Bail => Ok(exported("bail")),
        RuleSpec::Nullable => Ok(exported("nullable")),
        RuleSpec::Native { text, .. } => Ok(exported(text)),
        RuleSpec::Generated(rule) => generated_expression(rule, file, names),
    }
}

fn generated_expression(
    rule: &GeneratedRule,
    file: &mut PhpClassFile,
    names: &LaravelNames,
) -> Result<Expression, TargetFailure> {
    let mut writer = RuleWriter { file, names };

    match rule {
        GeneratedRule::Type {
            position,
            json_type,
            presence,
            nullability,
        } => {
            let json = writer.constant("TypeRule", json_type_constant(*json_type))?;
            let arguments = vec![
                writer.position(*position)?,
                json,
                writer.constant("Presence", presence_case(*presence))?,
                writer.constant("Nullability", nullability_case(*nullability))?,
            ];

            writer.construct("TypeRule", arguments)
        }
        GeneratedRule::Format {
            position,
            kind,
            blank_strings,
        } => {
            let arguments = vec![
                writer.position(*position)?,
                writer.constant("FormatRule", format_constant(*kind))?,
                writer.blank_strings(*blank_strings)?,
            ];

            writer.construct("FormatRule", arguments)
        }
        GeneratedRule::Number {
            position,
            bounds,
            multiple_of,
        } => {
            let mut arguments = vec![writer.position(*position)?];

            for (bound, literal) in bounds {
                arguments.push(named(
                    bound_argument(*bound),
                    Expression::Number(number_literal(literal)),
                ));
            }

            if let Some(step) = multiple_of {
                arguments.push(named("multipleOf", Expression::Integer(*step)));
            }

            writer.construct("NumberRule", arguments)
        }
        GeneratedRule::String {
            position,
            blank_strings,
            min_length,
            max_length,
            pattern,
        } => {
            let mut arguments = vec![
                writer.position(*position)?,
                writer.blank_strings(*blank_strings)?,
            ];

            if let Some(minimum) = min_length {
                arguments.push(named("minLength", Expression::Integer(*minimum)));
            }

            if let Some(maximum) = max_length {
                arguments.push(named("maxLength", Expression::Integer(*maximum)));
            }

            if let Some(written) = pattern {
                arguments.push(named("pattern", exported(written)));
            }

            writer.construct("StringRule", arguments)
        }
        GeneratedRule::Enum { position, values } => {
            let arguments = vec![writer.position(*position)?, string_list(values)];

            writer.construct("EnumRule", arguments)
        }
        GeneratedRule::UnknownKeys { position, declared } => {
            let arguments = vec![writer.position(*position)?, string_list(declared)];

            writer.construct("UnknownKeysRule", arguments)
        }
        GeneratedRule::ItemCount {
            position,
            min_items,
            max_items,
        } => {
            let mut arguments = vec![writer.position(*position)?];

            if let Some(minimum) = min_items {
                arguments.push(named("minItems", Expression::Integer(*minimum)));
            }

            if let Some(maximum) = max_items {
                arguments.push(named("maxItems", Expression::Integer(*maximum)));
            }

            writer.construct("ItemCountRule", arguments)
        }
    }
}

// What claims the runtime class names in the file while a rule is written.
struct RuleWriter<'file, 'names> {
    file: &'file mut PhpClassFile,
    names: &'names LaravelNames,
}

impl RuleWriter<'_, '_> {
    fn class_name(&mut self, runtime_class: &str) -> Result<String, TargetFailure> {
        Ok(self.file.name(&self.names.runtime(runtime_class)?))
    }

    fn constant(&mut self, runtime_class: &str, name: &str) -> Result<Argument, TargetFailure> {
        Ok(Argument::positional(static_member(
            &self.class_name(runtime_class)?,
            name,
        )))
    }

    fn position(&mut self, position: Position) -> Result<Argument, TargetFailure> {
        let case = match position {
            Position::Member => "Member",
            Position::Item => "Item",
        };

        self.constant("Position", case)
    }

    fn blank_strings(&mut self, checked: BlankStrings) -> Result<Argument, TargetFailure> {
        let case = match checked {
            BlankStrings::BlankOnly => "BlankOnly",
            BlankStrings::Every => "Every",
        };

        self.constant("BlankStrings", case)
    }

    // The input comes first, then the arguments the rule takes.
    fn construct(
        &mut self,
        runtime_class: &str,
        arguments: Vec<Argument>,
    ) -> Result<Expression, TargetFailure> {
        let mut all = vec![Argument::positional(variable(INPUT_PARAMETER))];

        all.extend(arguments);

        Ok(instance(&self.class_name(runtime_class)?, all))
    }
}

fn named(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}

fn string_list(values: &[String]) -> Argument {
    Argument::positional(Expression::List(
        values.iter().map(|value| exported(value)).collect(),
    ))
}

const fn json_type_constant(json_type: JsonType) -> &'static str {
    match json_type {
        JsonType::Integer => "INTEGER",
        JsonType::Number => "NUMBER",
        JsonType::Boolean => "BOOLEAN",
        JsonType::String => "STRING",
        JsonType::Object => "OBJECT",
        JsonType::Array => "ARRAY",
        JsonType::Any => "ANY",
    }
}

const fn presence_case(presence: Presence) -> &'static str {
    match presence {
        Presence::Required => "Required",
        Presence::Optional => "Optional",
    }
}

const fn nullability_case(nullability: Nullability) -> &'static str {
    match nullability {
        Nullability::NotNull => "NotNull",
        Nullability::Nullable => "Nullable",
    }
}

const fn format_constant(kind: FormatKind) -> &'static str {
    match kind {
        FormatKind::Uuid => "UUID",
        FormatKind::DateTime => "DATE_TIME",
    }
}

const fn bound_argument(bound: NumberBound) -> &'static str {
    bound.contract_rule()
}

// A decimal written as an integer literal stays one up to 18 digits; a longer one is a float.
fn number_literal(decimal: &str) -> String {
    if is_small_integer(decimal) || decimal.contains(['.', 'e', 'E']) {
        return decimal.to_owned();
    }

    format!("{decimal}.0")
}

fn is_small_integer(decimal: &str) -> bool {
    let digits = decimal.strip_prefix('-').unwrap_or(decimal);

    if digits == "0" {
        return true;
    }

    let Some(first) = digits.chars().next() else {
        return false;
    };

    first != '0'
        && digits.len() <= MAX_SMALL_INTEGER_DIGITS
        && digits.chars().all(|digit| digit.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_decimal_stays_an_integer_literal_up_to_eighteen_digits() {
        assert_eq!(number_literal("0"), "0");
        assert_eq!(number_literal("-12"), "-12");
        assert_eq!(number_literal("1.5"), "1.5");
        assert_eq!(number_literal("1e3"), "1e3");
        assert_eq!(number_literal("123456789012345678"), "123456789012345678");
        assert_eq!(
            number_literal("1234567890123456789"),
            "1234567890123456789.0"
        );
        assert_eq!(number_literal("007"), "007.0");
    }
}
