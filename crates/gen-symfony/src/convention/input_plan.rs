//! The shape of one operation's input as values (`InputConstraintFiles.php`): the path, query and
//! header members, the unknown-query policy and the body, each member with its JSON type, its
//! presence, its generated checks and the Symfony constraints that check the same rules. Under
//! `rules: native` a value rule is Symfony's own constraint where Symfony has one, its contract
//! rule in the constraint's payload, and a string with a pattern also gets the generated check
//! of the empty string, which `Regex` passes unchecked. Under `seampact-consistent` every rule
//! is generated. Enums, unknown keys and the formats are generated in both. Nothing here is PHP
//! text.

use seampact_diagnostics::InternalError;
use seampact_family_php::{pcre_pattern_of, refuse_pcre_delimiter};
use seampact_ir::{
    ArrayTypeUse, ContractIr, EnumTypeUse, KnownTypeUseRef, Operation, Param, RefTypeUse,
    Refinements, ScalarType, ScalarTypeUse, Schema, TypeUse, UnknownKeysPolicy, UnknownQuery,
};
use seampact_plan::server_forms::{
    Delivery, FORMAT_DATE_TIME, FORMAT_UUID, Refusals, handler_headers, integer_step_of_member,
};
use seampact_plan::target_options::RulesMode;
use seampact_target::{IrLocation, TargetFailure};

use crate::convention::number_bounds::{NumberBound, valid_bounds};

/// The modifiers of a pattern the generated check and `Regex` read under `rules: native`.
pub(crate) const NATIVE_PATTERN_MODIFIERS: &str = "u";

/// The modifiers of a pattern under `seampact-consistent`, which also forbids a trailing newline.
pub(crate) const CONSISTENT_PATTERN_MODIFIERS: &str = "uD";

const RECURSIVE_SCHEMA_FORM: &str = "schema.recursive";

/// The JSON type a member checks, the runtime enum's case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JsonType {
    /// `String`.
    String,
    /// `Integer`.
    Integer,
    /// `Number`.
    Number,
    /// `Boolean`.
    Boolean,
    /// `Object`.
    Object,
    /// `List`.
    List,
    /// `Any`.
    Any,
}

impl JsonType {
    /// The case of the runtime's `JsonType` enum.
    pub(crate) const fn case(self) -> &'static str {
        match self {
            Self::String => "String",
            Self::Integer => "Integer",
            Self::Number => "Number",
            Self::Boolean => "Boolean",
            Self::Object => "Object",
            Self::List => "List",
            Self::Any => "Any",
        }
    }
}

/// A string format the runtime checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormatCheck {
    /// `Format::Uuid`.
    Uuid,
    /// `Format::DateTime`.
    DateTime,
}

impl FormatCheck {
    /// The case of the runtime's `Format` enum.
    pub(crate) const fn case(self) -> &'static str {
        match self {
            Self::Uuid => "Uuid",
            Self::DateTime => "DateTime",
        }
    }
}

/// A rule the runtime checks from the member's `Checks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Check {
    /// The values of an enum.
    EnumValues(Vec<String>),
    /// A string format.
    Format(FormatCheck),
    /// `minLength`.
    MinLength(i64),
    /// `maxLength`.
    MaxLength(i64),
    /// The pattern, delimited, with its modifiers.
    Pattern(String),
    /// The pattern applies to the empty string only (`Regex` checks the rest).
    PatternScopeEmptyString,
    /// A number bound, its decimal as the IR writes it.
    Bound(NumberBound, String),
    /// The exact integer step of `multipleOf`.
    MultipleOf(i64),
    /// `minItems`.
    MinItems(i64),
    /// `maxItems`.
    MaxItems(i64),
}

/// What a Symfony constraint takes as its one argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConstraintValue {
    /// An integer: a length, a count, an integer step.
    Integer(i64),
    /// A decimal literal.
    Decimal(String),
    /// A delimited pattern.
    Pattern(String),
}

/// A Symfony constraint that checks a rule, with the rule in its payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NativeConstraint {
    /// The constraint's short name.
    pub constraint: &'static str,
    /// The name of its one argument.
    pub argument: &'static str,
    /// The argument's value.
    pub value: ConstraintValue,
    /// The constant of the runtime's `Rule` the payload names.
    pub rule_constant: &'static str,
}

/// Whether the member may be left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    /// The member must be there.
    Required,
    /// The member may be left out.
    Optional,
}

/// Whether the member admits null.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Nullability {
    /// Null is refused.
    NotNull,
    /// Null is admitted.
    Nullable,
}

/// What an object member does with a key it does not declare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnknownKeys {
    /// The key is refused.
    Refuse,
    /// The key is kept.
    Keep,
}

/// One checked member of the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberPlan {
    /// The JSON type.
    pub json_type: JsonType,
    /// Whether it may be left out.
    pub presence: Presence,
    /// Whether it admits null.
    pub nullability: Nullability,
    /// The generated checks.
    pub checks: Vec<Check>,
    /// The Symfony constraints.
    pub native: Vec<NativeConstraint>,
    /// The members of an object, by wire name; empty for none.
    pub properties: Vec<(String, MemberPlan)>,
    /// What an object does with an undeclared key; `Refuse` for any other member.
    pub unknown_keys: UnknownKeys,
    /// The items of a list.
    pub items: Option<Box<MemberPlan>>,
}

/// The input of one operation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct InputPlan {
    /// The path parameters.
    pub path: Vec<(String, MemberPlan)>,
    /// The query parameters.
    pub query: Vec<(String, MemberPlan)>,
    /// The header parameters.
    pub header: Vec<(String, MemberPlan)>,
    /// Whether a query key the operation does not declare is refused.
    pub refuses_unknown_query: bool,
    /// The body.
    pub body: Option<MemberPlan>,
    /// The names of the body's rule proofs.
    pub body_proofs: Vec<String>,
}

/// Plans the input of `operation`, one member at a time.
pub(crate) struct InputPlanner<'run> {
    ir: &'run ContractIr,
    rules: RulesMode,
    refusals: &'run mut Refusals,
    visiting: Vec<String>,
}

impl<'run> InputPlanner<'run> {
    /// A planner under `rules`.
    pub(crate) fn new(
        ir: &'run ContractIr,
        rules: RulesMode,
        refusals: &'run mut Refusals,
    ) -> Self {
        Self {
            ir,
            rules,
            refusals,
            visiting: Vec::new(),
        }
    }

    /// The input of `operation`, located at `at`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a type use that was kept and has no input check.
    pub(crate) fn plan(
        &mut self,
        operation: &Operation,
        at: &IrLocation,
    ) -> Result<InputPlan, TargetFailure> {
        let mut plan = InputPlan::default();
        let params_at = at.below(&["params"]);

        plan.path = self.params(true, &operation.params.path, &params_at.below(&["path"]))?;
        plan.query = self.params(false, &operation.params.query, &params_at.below(&["query"]))?;
        plan.header = self.params(
            false,
            &handler_headers(operation)
                .into_iter()
                .cloned()
                .collect::<Vec<Param>>(),
            &params_at.below(&["header"]),
        )?;
        plan.refuses_unknown_query = matches!(operation.unknown_query, UnknownQuery::Refuse(_));

        if let Some(input) = &operation.input {
            plan.body = Some(self.member(
                &input.schema,
                Requirement::of(true, Nullability::NotNull),
                &at.below(&["input", "schema"]),
            )?);
            plan.body_proofs = input
                .proofs
                .iter()
                .flatten()
                .map(|proof| proof.name.clone())
                .collect();
        }

        Ok(plan)
    }

    fn params(
        &mut self,
        always_required: bool,
        params: &[Param],
        at: &IrLocation,
    ) -> Result<Vec<(String, MemberPlan)>, TargetFailure> {
        let mut members = Vec::with_capacity(params.len());

        for (index, param) in params.iter().enumerate() {
            let required = always_required || param.required;
            let member = self.member(
                &param.r#type,
                Requirement::of(required, Nullability::NotNull),
                &at.below(&[&index.to_string(), "type"]),
            )?;

            members.push((param.name.clone(), member));
        }

        Ok(members)
    }

    fn member(
        &mut self,
        type_use: &TypeUse,
        requirement: Requirement,
        at: &IrLocation,
    ) -> Result<MemberPlan, TargetFailure> {
        let known = KnownTypeUseRef::try_from(type_use).map_err(|_| {
            InternalError::new(format!(
                "The {} type use was kept but has no input check.",
                type_use.tag()
            ))
        })?;
        let nullable = requirement.nullability == Nullability::Nullable || is_nullable_use(&known);
        let mut member = MemberPlan {
            json_type: JsonType::Any,
            presence: requirement.presence,
            nullability: if nullable {
                Nullability::Nullable
            } else {
                Nullability::NotNull
            },
            checks: Vec::new(),
            native: Vec::new(),
            properties: Vec::new(),
            unknown_keys: UnknownKeys::Refuse,
            items: None,
        };

        match known {
            KnownTypeUseRef::Scalar(scalar) => self.scalar(&mut member, scalar, at)?,
            KnownTypeUseRef::Enum(enum_use) => self.enumeration(&mut member, enum_use),
            KnownTypeUseRef::Ref(reference) => self.object(&mut member, reference)?,
            KnownTypeUseRef::Array(array) => self.list(&mut member, array, at)?,
            KnownTypeUseRef::Opaque(_) => {}
            KnownTypeUseRef::File(_) => {
                return Err(InternalError::new(
                    "The file type use was kept but has no input check.",
                )
                .into());
            }
        }

        Ok(member)
    }

    fn scalar(
        &mut self,
        member: &mut MemberPlan,
        scalar: &ScalarTypeUse,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        member.json_type = match &scalar.r#type {
            ScalarType::String => JsonType::String,
            ScalarType::Integer => JsonType::Integer,
            ScalarType::Number => JsonType::Number,
            ScalarType::Boolean => JsonType::Boolean,
            other @ ScalarType::Unknown(_) => {
                return Err(InternalError::new(format!(
                    "The scalar type '{}' was kept but has no JSON type.",
                    other.as_str()
                ))
                .into());
            }
        };

        if let Some(format) = &scalar.format {
            member.checks.push(Check::Format(format_check_of(format)?));
        }

        match member.json_type {
            JsonType::String => self.string_rules(member, &scalar.refinements, at),
            JsonType::Integer | JsonType::Number => self.number_rules(member, scalar, at)?,
            JsonType::Boolean | JsonType::Object | JsonType::List | JsonType::Any => {}
        }

        Ok(())
    }

    fn string_rules(
        &mut self,
        member: &mut MemberPlan,
        refinements: &Refinements,
        at: &IrLocation,
    ) {
        let native = self.rules == RulesMode::Native;
        let pattern = refinements.pattern.as_ref().and_then(|declared| {
            let modifiers = if native {
                NATIVE_PATTERN_MODIFIERS
            } else {
                CONSISTENT_PATTERN_MODIFIERS
            };
            let written = pcre_pattern_of(&declared.normalized, modifiers);

            if written.is_none() {
                refuse_pcre_delimiter(self.refusals, &at.below(&["refinements", "pattern"]));
            }

            written
        });

        if !native {
            if let Some(minimum) = refinements.min_length {
                member.checks.push(Check::MinLength(minimum));
            }

            if let Some(maximum) = refinements.max_length {
                member.checks.push(Check::MaxLength(maximum));
            }

            if let Some(written) = pattern {
                member.checks.push(Check::Pattern(written));
            }

            return;
        }

        if let Some(minimum) = refinements.min_length {
            member.native.push(NativeConstraint {
                constraint: "Length",
                argument: "min",
                value: ConstraintValue::Integer(minimum),
                rule_constant: "MIN_LENGTH",
            });
        }

        if let Some(maximum) = refinements.max_length {
            member.native.push(NativeConstraint {
                constraint: "Length",
                argument: "max",
                value: ConstraintValue::Integer(maximum),
                rule_constant: "MAX_LENGTH",
            });
        }

        if let Some(written) = pattern {
            member.native.push(NativeConstraint {
                constraint: "Regex",
                argument: "pattern",
                value: ConstraintValue::Pattern(written.clone()),
                rule_constant: "PATTERN",
            });
            member.checks.push(Check::Pattern(written));
            member.checks.push(Check::PatternScopeEmptyString);
        }
    }

    fn number_rules(
        &mut self,
        member: &mut MemberPlan,
        scalar: &ScalarTypeUse,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let native = self.rules == RulesMode::Native;

        for (bound, decimal) in valid_bounds(&scalar.refinements, at, self.refusals) {
            if native {
                member.native.push(NativeConstraint {
                    constraint: bound.constraint(),
                    argument: "value",
                    value: ConstraintValue::Decimal(decimal.to_owned()),
                    rule_constant: bound.rule_constant(),
                });
            } else {
                member.checks.push(Check::Bound(bound, decimal.to_owned()));
            }
        }

        // The exact integer step, which `DivisibleBy` divides exactly as ints and the generated
        // check as well.
        let step = integer_step_of_member(
            scalar,
            &at.below(&["refinements", "multipleOf"]),
            self.refusals,
        )?;

        let Some(step) = step else {
            return Ok(());
        };

        if native {
            member.native.push(NativeConstraint {
                constraint: "DivisibleBy",
                argument: "value",
                value: ConstraintValue::Integer(step),
                rule_constant: "MULTIPLE_OF",
            });
        } else {
            member.checks.push(Check::MultipleOf(step));
        }

        Ok(())
    }

    fn enumeration(&self, member: &mut MemberPlan, enum_use: &EnumTypeUse) {
        let values = match &enum_use.narrowed_to {
            Some(narrowing) => narrowing.values.clone(),
            None => self
                .ir
                .enums
                .get(&enum_use.r#enum)
                .map(|declaration| declaration.values.clone())
                .unwrap_or_default(),
        };

        member.json_type = JsonType::String;
        member.checks.push(Check::EnumValues(values));
    }

    fn object(
        &mut self,
        member: &mut MemberPlan,
        reference: &RefTypeUse,
    ) -> Result<(), TargetFailure> {
        let schema_id = reference.schema.as_str();
        let Some(Schema::Object(schema)) = self.ir.schemas.get(schema_id) else {
            return Err(InternalError::new(format!(
                "The schema '{schema_id}' was kept but is not an object."
            ))
            .into());
        };

        member.json_type = JsonType::Object;

        if self.visiting.iter().any(|visited| visited == schema_id) {
            self.refusals.waiting(
                RECURSIVE_SCHEMA_FORM,
                &format!("The schema '{schema_id}', which holds itself, in a request"),
                &IrLocation::root().below(&["schemas", schema_id]),
                Delivery::AfterOneZero,
            );

            return Ok(());
        }

        self.visiting.push(schema_id.to_owned());

        for (index, property) in schema.properties.iter().enumerate() {
            let at = IrLocation::root().below(&[
                "schemas",
                schema_id,
                "properties",
                &index.to_string(),
                "type",
            ]);
            let planned = self.member(
                &property.r#type,
                Requirement::of(
                    !property.optional,
                    if property.nullable {
                        Nullability::Nullable
                    } else {
                        Nullability::NotNull
                    },
                ),
                &at,
            );

            match planned {
                Ok(planned) => member.properties.push((property.name.clone(), planned)),
                Err(failure) => {
                    self.visiting.pop();

                    return Err(failure);
                }
            }
        }

        self.visiting.pop();

        let keeps = reference
            .unknown_keys
            .as_ref()
            .is_some_and(|keys| keys.policy != UnknownKeysPolicy::Refuse);

        if keeps {
            member.unknown_keys = UnknownKeys::Keep;
        }

        Ok(())
    }

    fn list(
        &mut self,
        member: &mut MemberPlan,
        array: &ArrayTypeUse,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let native = self.rules == RulesMode::Native;

        member.json_type = JsonType::List;

        for (value, constraint_argument, bound) in [
            (array.min_items, "min", ItemBound::Min),
            (array.max_items, "max", ItemBound::Max),
        ] {
            let Some(value) = value else {
                continue;
            };

            if native {
                member.native.push(NativeConstraint {
                    constraint: "Count",
                    argument: constraint_argument,
                    value: ConstraintValue::Integer(value),
                    rule_constant: bound.rule_constant(),
                });
            } else {
                member.checks.push(bound.check(value));
            }
        }

        member.items = Some(Box::new(self.member(
            &array.items,
            Requirement::of(true, Nullability::NotNull),
            &at.below(&["items"]),
        )?));

        Ok(())
    }
}

/// The bound of a list's item count.
#[derive(Debug, Clone, Copy)]
enum ItemBound {
    Min,
    Max,
}

impl ItemBound {
    const fn rule_constant(self) -> &'static str {
        match self {
            Self::Min => "MIN_ITEMS",
            Self::Max => "MAX_ITEMS",
        }
    }

    const fn check(self, value: i64) -> Check {
        match self {
            Self::Min => Check::MinItems(value),
            Self::Max => Check::MaxItems(value),
        }
    }
}

/// How a member is required and what nullability its declaration gives it.
#[derive(Debug, Clone, Copy)]
struct Requirement {
    presence: Presence,
    nullability: Nullability,
}

impl Requirement {
    const fn of(required: bool, nullability: Nullability) -> Self {
        Self {
            presence: if required {
                Presence::Required
            } else {
                Presence::Optional
            },
            nullability,
        }
    }
}

fn format_check_of(format: &str) -> Result<FormatCheck, TargetFailure> {
    match format {
        FORMAT_UUID => Ok(FormatCheck::Uuid),
        FORMAT_DATE_TIME => Ok(FormatCheck::DateTime),
        other => Err(InternalError::new(format!(
            "The format '{other}' was kept but has no generated check."
        ))
        .into()),
    }
}

fn is_nullable_use(known: &KnownTypeUseRef<'_>) -> bool {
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
