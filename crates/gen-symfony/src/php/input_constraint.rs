//! Each operation's generated input constraint and its validator (`InputConstraintFiles.php`):
//! the validator declares the operation's input shape, which the runtime walks on the decoded
//! input.

use seampact_code_model::{
    Argument, ArrayEntry, ArrayLayout, Declaration, Expression, Modifier, PHP, PhpClassFile,
    Statement, TypeUse, Visibility, class_declaration, class_members, exported, instance, method,
    named_argument as named, static_call, static_member,
};
use seampact_ir::{ContractIr, Operation};
use seampact_plan::server_forms::Refusals;
use seampact_plan::target_options::RulesMode;
use seampact_target::{IrLocation, TargetFailure};

use crate::convention::{
    Check, ConstraintValue, InputPlan, InputPlanner, MemberPlan, NativeConstraint, Nullability,
    Presence, UnknownKeys,
};
use crate::php::names::SymfonyNames;

const CONSTRAINTS_NAMESPACE: &str = "Symfony\\Component\\Validator\\Constraints";
const SHAPE_METHOD: &str = "shape";

/// What the input constraint of one operation is built from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct InputConstraintInput<'run> {
    /// The api's IR.
    pub ir: &'run ContractIr,
    /// The names of the api's classes.
    pub names: &'run SymfonyNames,
    /// Whose value rules the input checks use.
    pub rules: RulesMode,
    /// The operation.
    pub operation: &'run Operation,
    /// Where the operation sits in the IR.
    pub at: &'run IrLocation,
}

/// The constraint and its validator, each with the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a type use that has no input check or a runtime class the
/// runtime lacks.
pub(crate) fn input_constraint_declarations(
    input: &InputConstraintInput<'_>,
    refusals: &mut Refusals,
) -> Result<Vec<(PhpClassFile, Declaration)>, TargetFailure> {
    let names = input.names;
    let operation_id = input.operation.id.as_str();
    let (constraint_class, validator_class) = names.input_constraint(operation_id)?;
    let plan =
        InputPlanner::new(input.ir, input.rules, refusals).plan(input.operation, input.at)?;

    let mut constraint_file = PhpClassFile::new(&PHP, constraint_class);
    let constraint_parent = constraint_file.type_name(&names.runtime("InputConstraint")?);
    let mut constraint = class_declaration(
        constraint_file.short_name(),
        vec![format!(
            "The contract input of operation '{operation_id}', checked by its validator on the decoded input."
        )],
        vec![Modifier::Final],
    );

    constraint.extends = vec![TypeUse::named(&constraint_parent)];

    let mut validator_file = PhpClassFile::new(&PHP, validator_class);
    let validator_parent = validator_file.type_name(&names.runtime("InputConstraintValidator")?);
    let shape_type = validator_file.type_name(&names.runtime("InputShape")?);
    let shape = ShapeWriter {
        file: &mut validator_file,
        names,
    }
    .input_shape(&plan)?;
    let mut validator = class_declaration(
        validator_file.short_name(),
        vec![format!(
            "The members of the input of operation '{operation_id}', as the contract declares them."
        )],
        vec![Modifier::Final],
    );

    validator.extends = vec![TypeUse::named(&validator_parent)];
    validator.members = class_members(
        Vec::new(),
        vec![method(
            SHAPE_METHOD,
            Visibility::Protected,
            Vec::new(),
            Vec::new(),
            Some(TypeUse::named(&shape_type)),
            Some(vec![Statement::Return(Some(shape))]),
        )],
    );

    Ok(vec![
        (constraint_file, constraint),
        (validator_file, validator),
    ])
}

// Writes the plan as `new InputShape(...)`, naming each class through the validator's file.
struct ShapeWriter<'run> {
    file: &'run mut PhpClassFile,
    names: &'run SymfonyNames,
}

impl ShapeWriter<'_> {
    fn input_shape(&mut self, plan: &InputPlan) -> Result<Expression, TargetFailure> {
        let mut arguments = Vec::new();

        for (part, members) in [
            ("path", &plan.path),
            ("query", &plan.query),
            ("header", &plan.header),
        ] {
            if !members.is_empty() {
                arguments.push(named(part, self.members(members)?));
            }
        }

        if plan.refuses_unknown_query {
            arguments.push(named(
                "unknownQuery",
                self.runtime_case("KeyPolicy", "Refuse")?,
            ));
        }

        if let Some(body) = &plan.body {
            arguments.push(named("body", self.member(body)?));

            if !plan.body_proofs.is_empty() {
                arguments.push(named(
                    "bodyProofs",
                    Expression::List(plan.body_proofs.iter().map(|name| exported(name)).collect()),
                ));
            }
        }

        self.construct("InputShape", arguments)
    }

    fn members(&mut self, members: &[(String, MemberPlan)]) -> Result<Expression, TargetFailure> {
        let mut entries = Vec::with_capacity(members.len());

        for (name, member) in members {
            entries.push(ArrayEntry::keyed(exported(name), self.member(member)?));
        }

        Ok(Expression::Array {
            layout: ArrayLayout::OnePerLine,
            entries,
        })
    }

    // The arguments in the constructor's order: the JSON type, presence, nullability, checks,
    // native constraints, properties, unknown keys, items.
    fn member(&mut self, member: &MemberPlan) -> Result<Expression, TargetFailure> {
        let mut arguments = vec![Argument::positional(
            self.runtime_case("JsonType", member.json_type.case())?,
        )];

        if member.presence == Presence::Optional {
            arguments.push(named(
                "presence",
                self.runtime_case("Presence", "Optional")?,
            ));
        }

        if member.nullability == Nullability::Nullable {
            arguments.push(named(
                "nullability",
                self.runtime_case("Nullability", "Nullable")?,
            ));
        }

        if !member.checks.is_empty() {
            arguments.push(named("checks", self.checks(&member.checks)?));
        }

        if !member.native.is_empty() {
            let constraints = member
                .native
                .iter()
                .map(|constraint| self.native_constraint(constraint))
                .collect::<Result<Vec<_>, _>>()?;

            arguments.push(named("native", Expression::List(constraints)));
        }

        if !member.properties.is_empty() {
            arguments.push(named("properties", self.members(&member.properties)?));
        }

        if member.unknown_keys == UnknownKeys::Keep {
            arguments.push(named(
                "unknownKeys",
                self.runtime_case("KeyPolicy", "Keep")?,
            ));
        }

        if let Some(items) = &member.items {
            arguments.push(named("items", self.member(items)?));
        }

        self.construct("Member", arguments)
    }

    fn checks(&mut self, checks: &[Check]) -> Result<Expression, TargetFailure> {
        let mut arguments = Vec::with_capacity(checks.len());

        for check in checks {
            arguments.push(self.check(check)?);
        }

        let class = self.runtime_name("Checks")?;

        Ok(instance(&class, arguments))
    }

    fn check(&mut self, check: &Check) -> Result<Argument, TargetFailure> {
        Ok(match check {
            Check::EnumValues(values) => named(
                "enumValues",
                Expression::List(values.iter().map(|value| exported(value)).collect()),
            ),
            Check::Format(format) => named("format", self.runtime_case("Format", format.case())?),
            Check::MinLength(value) => named("minLength", Expression::Integer(*value)),
            Check::MaxLength(value) => named("maxLength", Expression::Integer(*value)),
            Check::Pattern(pattern) => named("pattern", exported(pattern)),
            Check::PatternScopeEmptyString => named(
                "patternScope",
                self.runtime_case("PatternScope", "EmptyStringOnly")?,
            ),
            Check::Bound(bound, decimal) => {
                named(bound.contract_rule(), Expression::Number(decimal.clone()))
            }
            Check::MultipleOf(step) => named("multipleOf", Expression::Integer(*step)),
            Check::MinItems(value) => named("minItems", Expression::Integer(*value)),
            Check::MaxItems(value) => named("maxItems", Expression::Integer(*value)),
        })
    }

    fn native_constraint(
        &mut self,
        constraint: &NativeConstraint,
    ) -> Result<Expression, TargetFailure> {
        let class = self.file.name(&format!(
            "{CONSTRAINTS_NAMESPACE}\\{}",
            constraint.constraint
        ));
        let value = match &constraint.value {
            ConstraintValue::Integer(value) => Expression::Integer(*value),
            ConstraintValue::Decimal(decimal) => Expression::Number(decimal.clone()),
            ConstraintValue::Pattern(pattern) => exported(pattern),
        };
        let rule = self.runtime_name("Rule")?;
        let payload = static_call(
            &rule,
            "payload",
            vec![static_member(&rule, constraint.rule_constant)],
        );

        Ok(instance(
            &class,
            vec![named(constraint.argument, value), named("payload", payload)],
        ))
    }

    // A creation on one line, or one argument per line with a trailing comma when it has two or
    // more or its one argument spans lines.
    fn construct(
        &mut self,
        runtime_class: &str,
        arguments: Vec<Argument>,
    ) -> Result<Expression, TargetFailure> {
        let class = self.runtime_name(runtime_class)?;
        let spreads = arguments.len() > 1
            || arguments
                .first()
                .is_some_and(|argument| spans_lines(&argument.value));

        if spreads {
            return Ok(Expression::NewOnePerLine { class, arguments });
        }

        Ok(instance(&class, arguments))
    }

    fn runtime_name(&mut self, simple_name: &str) -> Result<String, TargetFailure> {
        Ok(self.file.name(&self.names.runtime(simple_name)?))
    }

    fn runtime_case(
        &mut self,
        runtime_enum: &str,
        case: &str,
    ) -> Result<Expression, TargetFailure> {
        Ok(static_member(&self.runtime_name(runtime_enum)?, case))
    }
}

fn spans_lines(expression: &Expression) -> bool {
    match expression {
        Expression::NewOnePerLine { .. } => true,
        Expression::Array {
            layout: ArrayLayout::OnePerLine,
            entries,
        } => !entries.is_empty(),
        _ => false,
    }
}
