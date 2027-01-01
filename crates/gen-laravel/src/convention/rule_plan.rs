//! The validation rules of one operation as values (`MemberRules.php`): per rule key (`path.x`,
//! `query.x`, `body.a.*`, where `*` is each item of a list or each value of a map), `bail`, `nullable` on a nullable member, the generated type rule,
//! which also checks that a required member is there, then the value rules. Under
//! `rules: native` a value rule is Laravel's own where it has one; unknown keys, enums and
//! formats Laravel lacks are generated rules in both modes. Nothing here is PHP text.

use indexmap::IndexMap;
use seampact_diagnostics::InternalError;
use seampact_family_php::{pcre_pattern_of, refuse_pcre_delimiter};
use seampact_ir::{
    ArrayTypeUse, ContractIr, EnumTypeUse, KnownTypeUseRef, MapSchema, ObjectSchema, Operation,
    Param, RefTypeUse, Refinements, ScalarType, ScalarTypeUse, Schema, TypeUse, UnknownKeysPolicy,
    UnknownQuery,
};
use seampact_plan::server_forms::{
    Delivery, FORMAT_UUID, Refusals, handler_headers, integer_step_of_member,
};
use seampact_plan::target_options::RulesMode;
use seampact_target::{IrLocation, TargetFailure};

const NATIVE_PATTERN_MODIFIERS: &str = "u";
const CONSISTENT_PATTERN_MODIFIERS: &str = "uD";
const QUERY_PART: &str = "query";
const BODY_PART: &str = "body";
const KEY_SEPARATOR: &str = ".";
// Each item of a list, or each value of a map.
const EACH_KEY: &str = "*";
const RECURSIVE_SCHEMA_FORM: &str = "schema.recursive";

/// Whether the generated type rule requires the member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    /// The member must be there.
    Required,
    /// The member may be absent.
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

/// Where in the input a rule reads its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Position {
    /// A named member, or a value of a map.
    Member,
    /// An item of a list.
    Item,
}

/// Which strings a rule of Laravel's skips and the generated one checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlankStrings {
    /// Only blank strings: Laravel's own rule checks the rest.
    BlankOnly,
    /// Every string.
    Every,
}

/// The JSON type a member is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JsonType {
    /// An integer.
    Integer,
    /// A number.
    Number,
    /// A boolean.
    Boolean,
    /// A string.
    String,
    /// An object.
    Object,
    /// A list.
    Array,
    /// Any value.
    Any,
}

/// The formats a generated rule checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormatKind {
    /// A UUID.
    Uuid,
    /// A date and time.
    DateTime,
}

/// A bound of a number the generated number rule takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumberBound {
    /// `minimum`.
    Minimum,
    /// `maximum`.
    Maximum,
    /// `exclusiveMinimum`.
    ExclusiveMinimum,
    /// `exclusiveMaximum`.
    ExclusiveMaximum,
}

impl NumberBound {
    /// The contract rule's name, which is also the generated rule's argument.
    pub(crate) const fn contract_rule(self) -> &'static str {
        match self {
            Self::Minimum => "minimum",
            Self::Maximum => "maximum",
            Self::ExclusiveMinimum => "exclusiveMinimum",
            Self::ExclusiveMaximum => "exclusiveMaximum",
        }
    }
}

/// A rule the generated runtime checks, with the values it is built from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GeneratedRule {
    /// The member's JSON type, and its presence.
    Type {
        /// Where it reads.
        position: Position,
        /// The type.
        json_type: JsonType,
        /// Whether the member is required.
        presence: Presence,
        /// Whether null is admitted.
        nullability: Nullability,
    },
    /// A string format.
    Format {
        /// Where it reads.
        position: Position,
        /// The format.
        kind: FormatKind,
        /// Which strings it checks.
        blank_strings: BlankStrings,
    },
    /// The number bounds and step of a number.
    Number {
        /// Where it reads.
        position: Position,
        /// The declared bounds with their decimal literals, in the contract's order.
        bounds: Vec<(NumberBound, String)>,
        /// The exact integer step, when the member has one.
        multiple_of: Option<i64>,
    },
    /// The length and pattern of a string.
    String {
        /// Where it reads.
        position: Position,
        /// Which strings it checks.
        blank_strings: BlankStrings,
        /// The shortest length.
        min_length: Option<i64>,
        /// The longest length.
        max_length: Option<i64>,
        /// The PCRE pattern with its delimiters and modifiers.
        pattern: Option<String>,
    },
    /// The values of an enum.
    Enum {
        /// Where it reads.
        position: Position,
        /// The values.
        values: Vec<String>,
    },
    /// The keys an object or the query may hold.
    UnknownKeys {
        /// Where it reads.
        position: Position,
        /// The declared keys.
        declared: Vec<String>,
    },
    /// The item count of a list, under `rules: seampact-consistent`.
    ItemCount {
        /// Where it reads.
        position: Position,
        /// The fewest items.
        min_items: Option<i64>,
        /// The most items.
        max_items: Option<i64>,
    },
}

/// One rule of a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RuleSpec {
    /// Stop at the first failing rule.
    Bail,
    /// The member may be null.
    Nullable,
    /// Laravel's own rule.
    Native {
        /// The rule as Laravel writes it, such as `min:1`.
        text: String,
        /// The name `failed()` gives the rule.
        laravel_name: &'static str,
        /// The contract rule it checks.
        contract_rule: &'static str,
    },
    /// A rule of the generated runtime.
    Generated(GeneratedRule),
}

/// The rules of one operation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RulePlan {
    /// Each rule key and its rules, in the order the keys were first written.
    pub rules: IndexMap<String, Vec<RuleSpec>>,
    /// Each rule key, Laravel's name of a native rule on it, and its contract rule.
    pub native_names: IndexMap<String, IndexMap<&'static str, &'static str>>,
}

/// Plans the rules of one operation, member by member.
pub(crate) struct RulePlanner<'run> {
    ir: &'run ContractIr,
    mode: RulesMode,
    refusals: &'run mut Refusals,
    plan: RulePlan,
    visiting: Vec<String>,
    body_proof_names: Vec<String>,
}

impl<'run> RulePlanner<'run> {
    /// A planner under `mode`.
    pub(crate) fn new(ir: &'run ContractIr, mode: RulesMode, refusals: &'run mut Refusals) -> Self {
        Self {
            ir,
            mode,
            refusals,
            plan: RulePlan::default(),
            visiting: Vec::new(),
            body_proof_names: Vec::new(),
        }
    }

    /// The plan so far.
    pub(crate) fn finish(self) -> RulePlan {
        self.plan
    }

    /// Plans a path, query or header parameter under `part`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a type use no rule exists for.
    pub(crate) fn param(
        &mut self,
        part: &str,
        param: &Param,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let presence = if param.required {
            Presence::Required
        } else {
            Presence::Optional
        };
        let key = format!("{part}{KEY_SEPARATOR}{}", escape_wire_name(&param.name));

        self.member(
            &key,
            &param.r#type,
            Member {
                presence,
                declared: Nullability::NotNull,
                position: Position::Member,
            },
            &at.below(&["type"]),
        )
    }

    /// Refuses every query key the operation does not declare (`unknownQuery: refuse`).
    pub(crate) fn refuse_unknown_query(&mut self, declared: &[Param]) {
        let names = declared.iter().map(|param| param.name.clone()).collect();

        self.plan.rules.insert(
            QUERY_PART.to_owned(),
            vec![RuleSpec::Generated(GeneratedRule::UnknownKeys {
                position: Position::Member,
                declared: names,
            })],
        );
    }

    /// Plans the body; `proof_names` are the body fields of the operation's rule proofs, which
    /// the body also takes.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a type use no rule exists for.
    pub(crate) fn body(
        &mut self,
        schema: &TypeUse,
        proof_names: Vec<String>,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        self.body_proof_names = proof_names;

        self.member(
            BODY_PART,
            schema,
            Member {
                presence: Presence::Required,
                declared: Nullability::NotNull,
                position: Position::Member,
            },
            at,
        )
    }

    fn member(
        &mut self,
        key: &str,
        type_use: &TypeUse,
        member: Member,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let known = KnownTypeUseRef::try_from(type_use).map_err(|_| {
            InternalError::new(format!(
                "The {} type use was kept but has no rule.",
                type_use.tag()
            ))
        })?;
        let nullable = member.declared == Nullability::Nullable || is_nullable_use(&known);
        let nullability = if nullable {
            Nullability::Nullable
        } else {
            Nullability::NotNull
        };
        let mut rules = vec![RuleSpec::Bail];

        if nullable {
            rules.push(RuleSpec::Nullable);
        }

        rules.push(RuleSpec::Generated(GeneratedRule::Type {
            position: member.position,
            json_type: json_type_of(&known),
            presence: member.presence,
            nullability,
        }));
        self.plan.rules.insert(key.to_owned(), rules);

        match known {
            KnownTypeUseRef::Scalar(scalar) => self.scalar(key, scalar, member.position, at),
            KnownTypeUseRef::Enum(enum_use) => {
                self.enumeration(key, enum_use, member.position);

                Ok(())
            }
            KnownTypeUseRef::Ref(reference) => self.reference(key, reference, member.position),
            KnownTypeUseRef::Array(array) => self.list(key, array, member.position, at),
            KnownTypeUseRef::Opaque(_) => Ok(()),
            KnownTypeUseRef::File(_) => {
                Err(InternalError::new("The file type use was kept but has no rule.").into())
            }
        }
    }

    fn scalar(
        &mut self,
        key: &str,
        scalar: &ScalarTypeUse,
        position: Position,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        let native_uuid =
            scalar.format.as_deref() == Some(FORMAT_UUID) && self.mode == RulesMode::Native;

        if native_uuid {
            self.add_native(key, "uuid".to_owned(), "Uuid", "format");
        }

        if let Some(format) = &scalar.format {
            self.push_generated(
                key,
                GeneratedRule::Format {
                    position,
                    kind: if format == FORMAT_UUID {
                        FormatKind::Uuid
                    } else {
                        FormatKind::DateTime
                    },
                    blank_strings: if native_uuid {
                        BlankStrings::BlankOnly
                    } else {
                        BlankStrings::Every
                    },
                },
            );
        }

        if matches!(scalar.r#type, ScalarType::Integer | ScalarType::Number) {
            let step = integer_step_of_member(
                scalar,
                &at.below(&["refinements", "multipleOf"]),
                self.refusals,
            )?;

            self.number(key, &scalar.refinements, step, position);
        } else if scalar.r#type == ScalarType::String {
            self.string(key, &scalar.refinements, position, at);
        }

        Ok(())
    }

    // Under seampact-consistent the step is the exact integer step; Laravel's `multiple_of`
    // divides the literal exactly.
    fn number(
        &mut self,
        key: &str,
        refinements: &Refinements,
        step: Option<i64>,
        position: Position,
    ) {
        let bounds = [
            (NumberBound::Minimum, &refinements.minimum, "gte", "Gte"),
            (NumberBound::Maximum, &refinements.maximum, "lte", "Lte"),
            (
                NumberBound::ExclusiveMinimum,
                &refinements.exclusive_minimum,
                "gt",
                "Gt",
            ),
            (
                NumberBound::ExclusiveMaximum,
                &refinements.exclusive_maximum,
                "lt",
                "Lt",
            ),
        ];
        let declared_bounds: Vec<_> = bounds
            .iter()
            .filter_map(|(bound, literal, laravel_rule, laravel_name)| {
                literal
                    .as_ref()
                    .map(|literal| (*bound, literal.as_str(), *laravel_rule, *laravel_name))
            })
            .collect();
        let multiple_of = refinements.multiple_of.as_ref();

        if declared_bounds.is_empty() && multiple_of.is_none() {
            return;
        }

        if self.mode == RulesMode::SeampactConsistent {
            self.push_generated(
                key,
                GeneratedRule::Number {
                    position,
                    bounds: declared_bounds
                        .iter()
                        .map(|(bound, literal, _, _)| (*bound, (*literal).to_owned()))
                        .collect(),
                    multiple_of: step,
                },
            );

            return;
        }

        self.add_native(key, "numeric:strict".to_owned(), "Numeric", "type");

        for (bound, literal, laravel_rule, laravel_name) in declared_bounds {
            self.add_native(
                key,
                format!("{laravel_rule}:{literal}"),
                laravel_name,
                bound.contract_rule(),
            );
        }

        if let Some(literal) = multiple_of {
            self.add_native(
                key,
                format!("multiple_of:{}", literal.as_str()),
                "MultipleOf",
                "multipleOf",
            );
        }
    }

    fn string(
        &mut self,
        key: &str,
        refinements: &Refinements,
        position: Position,
        at: &IrLocation,
    ) {
        if refinements.min_length.is_none()
            && refinements.max_length.is_none()
            && refinements.pattern.is_none()
        {
            return;
        }

        let native = self.mode == RulesMode::Native;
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

        if native {
            if let Some(minimum) = refinements.min_length {
                self.add_native(key, format!("min:{minimum}"), "Min", "minLength");
            }

            if let Some(maximum) = refinements.max_length {
                self.add_native(key, format!("max:{maximum}"), "Max", "maxLength");
            }

            if let Some(written) = &pattern {
                self.add_native(key, format!("regex:{written}"), "Regex", "pattern");
            }
        }

        self.push_generated(
            key,
            GeneratedRule::String {
                position,
                blank_strings: if native {
                    BlankStrings::BlankOnly
                } else {
                    BlankStrings::Every
                },
                min_length: refinements.min_length,
                max_length: refinements.max_length,
                pattern,
            },
        );
    }

    fn enumeration(&mut self, key: &str, enum_use: &EnumTypeUse, position: Position) {
        let values = match &enum_use.narrowed_to {
            Some(narrowing) => narrowing.values.clone(),
            None => self
                .ir
                .enums
                .get(&enum_use.r#enum)
                .map(|declaration| declaration.values.clone())
                .unwrap_or_default(),
        };

        self.push_generated(key, GeneratedRule::Enum { position, values });
    }

    fn reference(
        &mut self,
        key: &str,
        reference: &RefTypeUse,
        position: Position,
    ) -> Result<(), TargetFailure> {
        let schema_id = reference.schema.as_str();
        let ir = self.ir;
        let Some(schema @ (Schema::Object(_) | Schema::Map(_))) = ir.schemas.get(schema_id) else {
            return Ok(());
        };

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

        match schema {
            Schema::Object(object) => {
                let policy_refuses = reference
                    .unknown_keys
                    .as_ref()
                    .is_none_or(|keys| keys.policy == UnknownKeysPolicy::Refuse);

                if policy_refuses {
                    self.refuse_unknown_keys(key, object, position);
                }

                self.properties(key, schema_id, object)?;
            }
            Schema::Map(map) => self.map_values(key, schema_id, map)?,
            _ => {}
        }

        self.visiting.pop();

        Ok(())
    }

    fn refuse_unknown_keys(&mut self, key: &str, schema: &ObjectSchema, position: Position) {
        let mut declared: Vec<String> = schema
            .properties
            .iter()
            .map(|property| property.name.clone())
            .collect();

        if key == BODY_PART {
            declared.extend(self.body_proof_names.iter().cloned());
        }

        self.push_generated(key, GeneratedRule::UnknownKeys { position, declared });
    }

    fn properties(
        &mut self,
        key: &str,
        schema_id: &str,
        schema: &ObjectSchema,
    ) -> Result<(), TargetFailure> {
        for (index, property) in schema.properties.iter().enumerate() {
            let at = IrLocation::root().below(&[
                "schemas",
                schema_id,
                "properties",
                &index.to_string(),
                "type",
            ]);

            self.member(
                &format!("{key}{KEY_SEPARATOR}{}", escape_wire_name(&property.name)),
                &property.r#type,
                Member {
                    presence: if property.optional {
                        Presence::Optional
                    } else {
                        Presence::Required
                    },
                    declared: if property.nullable {
                        Nullability::Nullable
                    } else {
                        Nullability::NotNull
                    },
                    position: Position::Member,
                },
                &at,
            )?;
        }

        Ok(())
    }

    // Laravel expands `*` to each key the map holds, whatever the key: the input tree escapes it.
    fn map_values(
        &mut self,
        key: &str,
        schema_id: &str,
        map: &MapSchema,
    ) -> Result<(), TargetFailure> {
        self.member(
            &format!("{key}{KEY_SEPARATOR}{EACH_KEY}"),
            &map.values,
            Member {
                presence: Presence::Required,
                declared: Nullability::NotNull,
                position: Position::Member,
            },
            &IrLocation::root().below(&["schemas", schema_id, "values"]),
        )
    }

    fn list(
        &mut self,
        key: &str,
        array: &ArrayTypeUse,
        position: Position,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        if array.min_items.is_some() || array.max_items.is_some() {
            if self.mode == RulesMode::Native {
                if let Some(minimum) = array.min_items {
                    self.add_native(key, format!("min:{minimum}"), "Min", "minItems");
                }

                if let Some(maximum) = array.max_items {
                    self.add_native(key, format!("max:{maximum}"), "Max", "maxItems");
                }
            } else {
                self.push_generated(
                    key,
                    GeneratedRule::ItemCount {
                        position,
                        min_items: array.min_items,
                        max_items: array.max_items,
                    },
                );
            }
        }

        self.member(
            &format!("{key}{KEY_SEPARATOR}{EACH_KEY}"),
            &array.items,
            Member {
                presence: Presence::Required,
                declared: Nullability::NotNull,
                position: Position::Item,
            },
            &at.below(&["items"]),
        )
    }

    fn add_native(
        &mut self,
        key: &str,
        text: String,
        laravel_name: &'static str,
        contract_rule: &'static str,
    ) {
        self.plan
            .rules
            .entry(key.to_owned())
            .or_default()
            .push(RuleSpec::Native {
                text,
                laravel_name,
                contract_rule,
            });
        self.plan
            .native_names
            .entry(key.to_owned())
            .or_default()
            .insert(laravel_name, contract_rule);
    }

    fn push_generated(&mut self, key: &str, rule: GeneratedRule) {
        self.plan
            .rules
            .entry(key.to_owned())
            .or_default()
            .push(RuleSpec::Generated(rule));
    }
}

// What a member is declared as, beside its type use.
#[derive(Debug, Clone, Copy)]
struct Member {
    presence: Presence,
    declared: Nullability,
    position: Position,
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

fn json_type_of(known: &KnownTypeUseRef<'_>) -> JsonType {
    match known {
        KnownTypeUseRef::Scalar(scalar) => match scalar.r#type {
            ScalarType::Integer => JsonType::Integer,
            ScalarType::Number => JsonType::Number,
            ScalarType::Boolean => JsonType::Boolean,
            _ => JsonType::String,
        },
        KnownTypeUseRef::Ref(_) => JsonType::Object,
        KnownTypeUseRef::Array(_) => JsonType::Array,
        KnownTypeUseRef::Opaque(_) => JsonType::Any,
        KnownTypeUseRef::Enum(_) | KnownTypeUseRef::File(_) => JsonType::String,
    }
}

/// The rules of `operation`: its path, query and handler header parameters, the refusal of an
/// undeclared query key under `unknownQuery: refuse`, and its body.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a type use no rule exists for.
pub(crate) fn plan_operation_rules(
    ir: &ContractIr,
    mode: RulesMode,
    operation: &Operation,
    at: &IrLocation,
    refusals: &mut Refusals,
) -> Result<RulePlan, TargetFailure> {
    let mut planner = RulePlanner::new(ir, mode, refusals);
    let parts: [(&str, &str, Vec<&Param>); 3] = [
        ("path", "path", operation.params.path.iter().collect()),
        ("query", "query", operation.params.query.iter().collect()),
        ("headers", "header", handler_headers(operation)),
    ];

    for (part, location_key, params) in parts {
        for (index, param) in params.into_iter().enumerate() {
            let param_at = at.below(&["params", location_key, &index.to_string()]);

            planner.param(part, param, &param_at)?;
        }
    }

    if matches!(operation.unknown_query, UnknownQuery::Refuse(_)) {
        planner.refuse_unknown_query(&operation.params.query);
    }

    if let Some(input) = &operation.input {
        let proof_names = input
            .proofs
            .iter()
            .flatten()
            .map(|proof| proof.name.clone())
            .collect();

        planner.body(&input.schema, proof_names, &at.below(&["input", "schema"]))?;
    }

    Ok(planner.finish())
}

/// The wire name as a rule key segment: `~`, `.`, `*` and `\` escaped, so a name never reads as
/// a path (`InputTree::escape`). Laravel reads `\.` in a rule key as a dot of the name.
pub(crate) fn escape_wire_name(wire_name: &str) -> String {
    let mut escaped = String::with_capacity(wire_name.len());

    for character in wire_name.chars() {
        match character {
            '~' => escaped.push_str("~0"),
            '.' => escaped.push_str("~1"),
            '*' => escaped.push_str("~2"),
            '\\' => escaped.push_str("~3"),
            other => escaped.push(other),
        }
    }

    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wire_name_escapes_the_characters_a_key_path_reads() {
        assert_eq!(escape_wire_name("a.b*c~d"), "a~1b~2c~0d");
        assert_eq!(escape_wire_name("a\\"), "a~3");
        assert_eq!(escape_wire_name("Idempotency-Key"), "Idempotency-Key");
    }
}
