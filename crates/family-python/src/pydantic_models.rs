//! The `schemas` module `FastAPI` and Ninja share: a `StrEnum` per enum and a strict, frozen
//! Pydantic model per object schema, each member typed by the runtime's type layer, its value
//! rules written as Pydantic's own `Field` constraints or as the runtime's validators.

use std::collections::{BTreeMap, HashSet};

use seampact_code_model::{
    Argument, CallSplit, Expression, Import, Item, Member, SourceFile, Statement, StringEscapes,
    TypeUse, is_nullable, named_argument, python_import_groups, string_literal,
};
use seampact_diagnostics::InternalError;
use seampact_ir::{
    ArrayTypeUse, ContractIr, DecimalLiteral, EnumId, EnumTypeUse, KnownSchemaRef, KnownTypeUseRef,
    ObjectSchema, Property, RefTypeUse, Refinements, ScalarType, ScalarTypeUse, SchemaId,
    TypeUse as IrTypeUse,
};
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::{IrLocation, TargetFailure};

use crate::class_parts::{
    call, call_with, constant, field, generic, method, super_call, undocumented_class,
};
use crate::module_imports::{ABC_ALIAS, HOOKS_ALIAS, PYDANTIC_ALIAS, TYPING_ALIAS, module_import};
use crate::number_literal::number_literal;
use crate::python_names::ApiNames;
use crate::redacted_reprs::{REDACTED_CLASS, redacted_marker_class};

const SEAMPACT_ALIAS: &str = "_seampact";
const ENUM_ALIAS: &str = "_enum";
const MODEL_CONFIG: &str = "_MODEL_CONFIG";
const OBJECT_TYPE: &str = "object";

/// The module of the runtime's type layer.
const RUNTIME_MODULE: &str = "seampact.codegen.runtime.pydantic";

/// The runtime type each string `format` is read as.
const FORMAT_TYPES: [(&str, &str); 4] = [
    ("date-time", "WireDateTime"),
    ("date", "WireDate"),
    ("uuid", "WireUuid"),
    ("decimal", "WireDecimal"),
];

/// The distribution of the models' validation library.
pub const PYDANTIC_PACKAGE: &str = "pydantic";

/// The major of that library the generated models are written for.
pub const PYDANTIC_MAJOR: &str = "2";

/// Where the value rules of a model member are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesMode {
    /// Pydantic's own `Field` constraints.
    Native,
    /// The runtime's validators, which check as the other targets do.
    SeampactConsistent,
}

/// The `schemas` module of the api `ir` describes: its enums, then its object models, each after
/// the models its members name.
///
/// A map or a union schema, and a form this generator does not write, are refused through
/// `refusals`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name `names` lacks or a bound that is not a decimal.
pub fn pydantic_schemas_module(
    ir: &ContractIr,
    names: &ApiNames,
    rules: RulesMode,
    refusals: &mut Refusals,
) -> Result<SourceFile, TargetFailure> {
    let mut emission = Emission::new(ir, names, rules, refusals);

    emission.items.push(model_config());
    emission.enums()?;

    for schema_id in emission.dependency_order() {
        emission.model(schema_id)?;
    }

    emission.refuse_other_schemas();

    Ok(SourceFile {
        namespace: None,
        doc: vec![format!("The schema types of api '{}'.", ir.api.id)],
        import_groups: python_import_groups(&emission.imports),
        items: emission.items,
    })
}

// `_MODEL_CONFIG = _pydantic.ConfigDict(...)`, one argument per line.
fn model_config() -> Item {
    let arguments = vec![
        named_argument("strict", Expression::Boolean(true)),
        named_argument("frozen", Expression::Boolean(true)),
        named_argument("extra", Expression::StringLiteral("forbid".to_owned())),
        named_argument("protected_namespaces", Expression::Tuple(Vec::new())),
        named_argument(
            "regex_engine",
            Expression::StringLiteral("rust-regex".to_owned()),
        ),
        named_argument("allow_inf_nan", Expression::Boolean(false)),
        named_argument("hide_input_in_errors", Expression::Boolean(true)),
    ];

    Item::Script(vec![Statement::Assign {
        target: Expression::Name(MODEL_CONFIG.to_owned()),
        value: Expression::SplitCall {
            callee: Box::new(Expression::Name(format!("{PYDANTIC_ALIAS}.ConfigDict"))),
            arguments,
            split: CallSplit::Explode,
        },
    }])
}

struct Emission<'run> {
    ir: &'run ContractIr,
    names: &'run ApiNames,
    rules: RulesMode,
    refusals: &'run mut Refusals,
    imports: Vec<Import>,
    items: Vec<Item>,
    // The object schemas by id, which is also the order models are visited in.
    objects: BTreeMap<&'run str, &'run ObjectSchema>,
    defined: HashSet<&'run str>,
    redacted_declared: bool,
}

impl<'run> Emission<'run> {
    fn new(
        ir: &'run ContractIr,
        names: &'run ApiNames,
        rules: RulesMode,
        refusals: &'run mut Refusals,
    ) -> Self {
        let mut objects = BTreeMap::new();

        for (schema_id, schema) in &ir.schemas {
            if let Ok(KnownSchemaRef::Object(object)) = KnownSchemaRef::try_from(schema) {
                objects.insert(schema_id.as_str(), object);
            }
        }

        Self {
            ir,
            names,
            rules,
            refusals,
            imports: vec![
                module_import("pydantic", PYDANTIC_ALIAS),
                module_import("typing", TYPING_ALIAS),
                module_import(RUNTIME_MODULE, SEAMPACT_ALIAS),
            ],
            items: Vec::new(),
            objects,
            defined: HashSet::new(),
            redacted_declared: false,
        }
    }

    fn import(&mut self, path: &str, alias: &str) -> String {
        self.imports.push(module_import(path, alias));

        alias.to_owned()
    }

    // Each object schema after the schemas its members name; a cycle names the later class as
    // a string.
    fn dependency_order(&self) -> Vec<&'run str> {
        let mut ordered = Vec::new();
        let mut seen = HashSet::new();

        for schema_id in self.objects.keys() {
            self.visit(schema_id, &mut seen, &mut ordered);
        }

        ordered
    }

    fn visit(
        &self,
        schema_id: &'run str,
        seen: &mut HashSet<&'run str>,
        ordered: &mut Vec<&'run str>,
    ) {
        if !seen.insert(schema_id) {
            return;
        }

        if let Some(schema) = self.objects.get(schema_id) {
            for member in &schema.properties {
                let referenced = referenced_schema(&member.r#type)
                    .and_then(|referenced| self.objects.get_key_value(referenced.as_str()));

                if let Some((referenced, _)) = referenced {
                    self.visit(referenced, seen, ordered);
                }
            }
        }

        ordered.push(schema_id);
    }

    fn enums(&mut self) -> Result<(), TargetFailure> {
        let mut enum_ids: Vec<&EnumId> = self.ir.enums.keys().collect();

        enum_ids.sort_by(|left, right| left.as_str().cmp(right.as_str()));

        for enum_id in enum_ids {
            let id = enum_id.as_str();
            let class = self.names.enum_classes.get(id).ok_or_else(|| {
                InternalError::new(format!("the names hold no class for enum '{id}'"))
            })?;
            let values = self.names.enum_members.get(id).ok_or_else(|| {
                InternalError::new(format!("the names hold no members for enum '{id}'"))
            })?;
            let members: Vec<Member> = values
                .iter()
                .map(|(value, member)| {
                    constant(member, None, Expression::StringLiteral(value.clone()))
                })
                .collect();
            let base = format!("{}.StrEnum", self.import("enum", ENUM_ALIAS));

            self.items.push(Item::Declaration(undocumented_class(
                class,
                vec![TypeUse::named(&base)],
                members,
            )));
        }

        Ok(())
    }

    fn model(&mut self, schema_id: &'run str) -> Result<(), TargetFailure> {
        let Some(schema) = self.objects.get(schema_id).copied() else {
            return Err(InternalError::new(format!("no object schema '{schema_id}'")).into());
        };
        let class = self.names.schema_classes.get(schema_id).ok_or_else(|| {
            InternalError::new(format!("the names hold no class for schema '{schema_id}'"))
        })?;
        let attributes = self.names.members.get(schema_id);
        let at = IrLocation::schema_location(schema_id);
        let mut members = vec![constant(
            "model_config",
            None,
            Expression::Name(MODEL_CONFIG.to_owned()),
        )];
        let mut sensitive: Vec<&str> = Vec::new();

        for (index, property) in schema.properties.iter().enumerate() {
            let Some(attribute) = attributes.and_then(|named| named.get(&property.name)) else {
                continue;
            };

            members.push(self.member(attribute, property, &at.below_index("properties", index))?);

            if is_sensitive(property) {
                sensitive.push(attribute);
            }
        }

        if !sensitive.is_empty() {
            let repr_args = self.redacted_repr_args(&sensitive);

            members.push(repr_args);
        }

        self.defined.insert(schema_id);
        self.items.push(Item::Declaration(undocumented_class(
            class,
            vec![TypeUse::named(&format!("{PYDANTIC_ALIAS}.BaseModel"))],
            members,
        )));

        Ok(())
    }

    // The `__repr_args__` that prints each sensitive attribute `[redacted]`; `model_dump` still
    // shows it.
    fn redacted_repr_args(&mut self, attributes: &[&str]) -> Member {
        let abc = self.import("collections.abc", ABC_ALIAS);

        self.declare_redacted();

        let redacted = call(
            "frozenset",
            vec![Expression::Set(
                attributes
                    .iter()
                    .map(|attribute| Expression::StringLiteral((*attribute).to_owned()))
                    .collect(),
            )],
        );
        let name = || Expression::Variable("name".to_owned());
        let yielded = Statement::Yield(vec![
            name(),
            Expression::Conditional {
                condition: Box::new(Expression::Contains {
                    item: Box::new(name()),
                    collection: Box::new(redacted),
                }),
                then: Box::new(call(REDACTED_CLASS, Vec::new())),
                otherwise: Box::new(Expression::Variable("value".to_owned())),
            },
        ]);
        let pair = generic(
            "tuple",
            vec![TypeUse::named("str").nullable(), TypeUse::named("object")],
        );

        Member::Method(method(
            "__repr_args__",
            Vec::new(),
            generic(&format!("{abc}.Iterator"), vec![pair]),
            Some(vec![Statement::ForIn {
                binding: "name, value".to_owned(),
                iterable: super_call("__repr_args__", Vec::new()),
                body: vec![yielded],
            }]),
        ))
    }

    fn declare_redacted(&mut self) {
        if self.redacted_declared {
            return;
        }

        self.redacted_declared = true;
        self.items.push(Item::Declaration(redacted_marker_class()));
    }

    fn member(
        &mut self,
        attribute: &str,
        property: &Property,
        at: &IrLocation,
    ) -> Result<Member, TargetFailure> {
        let annotation = self.annotation(&property.r#type, &at.below(&["type"]))?;
        let nullable = property.nullable || is_nullable(&property.r#type);

        if property.default.is_some() {
            self.refusals.waiting(
                "member.default",
                "A member with a default",
                &at.below(&["default"]),
                Delivery::Consumer,
            );
        }

        if property.optional && nullable {
            let hooks = self.import("seampact.hooks", HOOKS_ALIAS);

            return Ok(field(
                attribute,
                generic(&format!("{hooks}.Field"), vec![annotation.nullable()]),
                Some(Expression::Name(format!("{hooks}.Absent.ABSENT"))),
            ));
        }

        if property.optional {
            return Ok(field(
                attribute,
                generic(&format!("{SEAMPACT_ALIAS}.Omittable"), vec![annotation]),
                Some(Expression::Null),
            ));
        }

        Ok(field(
            attribute,
            if nullable {
                annotation.nullable()
            } else {
                annotation
            },
            None,
        ))
    }

    fn annotation(
        &mut self,
        type_use: &IrTypeUse,
        at: &IrLocation,
    ) -> Result<TypeUse, TargetFailure> {
        let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
            return Ok(self.unwritten_kind(type_use.tag(), at));
        };

        match known {
            KnownTypeUseRef::Scalar(scalar) => self.scalar(scalar, at),
            KnownTypeUseRef::Enum(enumeration) => Ok(self.enum_use(enumeration, at)),
            KnownTypeUseRef::Ref(reference) => Ok(self.reference(reference, at)),
            KnownTypeUseRef::Array(array) => self.array(array, at),
            KnownTypeUseRef::Opaque(_) => Ok(TypeUse::named(&format!("{SEAMPACT_ALIAS}.Opaque"))),
            KnownTypeUseRef::File(_) => Ok(self.unwritten_kind(type_use.tag(), at)),
        }
    }

    fn unwritten_kind(&mut self, kind: &str, at: &IrLocation) -> TypeUse {
        self.refusals.waiting(
            &format!("type.{kind}"),
            &format!("A type use of kind '{kind}'"),
            at,
            Delivery::Consumer,
        );

        TypeUse::named(OBJECT_TYPE)
    }

    fn reference(&mut self, reference: &RefTypeUse, at: &IrLocation) -> TypeUse {
        let schema_id = reference.schema.as_str();
        let name = self
            .names
            .schema_classes
            .get(schema_id)
            .filter(|_| self.objects.contains_key(schema_id));

        let Some(name) = name else {
            self.refusals.inconsistent(
                "schema.ref.missing",
                &format!("No object schema '{schema_id}'"),
                at,
            );

            return TypeUse::named(OBJECT_TYPE);
        };

        if self.defined.contains(schema_id) {
            return TypeUse::named(name);
        }

        TypeUse::named(&string_literal(name, StringEscapes::Python))
    }

    fn array(&mut self, array: &ArrayTypeUse, at: &IrLocation) -> Result<TypeUse, TargetFailure> {
        let items = self.annotation(&array.items, &at.below(&["items"]))?;
        let rules = self.length_rules(array.min_items, array.max_items);

        Ok(annotated(generic("list", vec![items]), rules))
    }

    fn enum_use(&mut self, enumeration: &EnumTypeUse, at: &IrLocation) -> TypeUse {
        if enumeration.narrowed_to.is_some() {
            self.refusals.waiting(
                "enum.narrowed",
                "An enum narrowed at its use",
                at,
                Delivery::Consumer,
            );
        }

        let enum_id = enumeration.r#enum.as_str();

        let Some(name) = self.names.enum_classes.get(enum_id) else {
            self.refusals
                .inconsistent("enum.missing", &format!("No enum '{enum_id}'"), at);

            return TypeUse::named("str");
        };

        annotated(
            TypeUse::named(name),
            vec![call(
                &format!("{SEAMPACT_ALIAS}.enum_from_wire"),
                vec![Expression::Name(name.clone())],
            )],
        )
    }

    fn scalar(
        &mut self,
        scalar: &ScalarTypeUse,
        at: &IrLocation,
    ) -> Result<TypeUse, TargetFailure> {
        if let ScalarType::Unknown(unknown) = &scalar.r#type {
            self.refusals
                .unknown_value(&at.below(&["type"]), unknown.as_str());

            return Ok(TypeUse::named(OBJECT_TYPE));
        }

        let base = TypeUse::named(&self.scalar_base(scalar, at));
        let rules = self.value_rules(&scalar.refinements, &scalar.r#type)?;

        Ok(annotated(base, rules))
    }

    fn scalar_base(&mut self, scalar: &ScalarTypeUse, at: &IrLocation) -> String {
        if let Some(format) = &scalar.format {
            let wire_type = FORMAT_TYPES
                .iter()
                .find(|(written, _)| written == format)
                .map(|(_, wire_type)| *wire_type);

            let Some(wire_type) = wire_type else {
                self.refusals.waiting(
                    &format!("format.{format}"),
                    &format!("The format '{format}'"),
                    at,
                    Delivery::Consumer,
                );

                return "str".to_owned();
            };

            return format!("{SEAMPACT_ALIAS}.{wire_type}");
        }

        match &scalar.r#type {
            ScalarType::Integer => format!("{SEAMPACT_ALIAS}.WholeNumber"),
            ScalarType::Number => "float".to_owned(),
            ScalarType::Boolean => "bool".to_owned(),
            ScalarType::String | ScalarType::Unknown(_) => "str".to_owned(),
        }
    }

    fn value_rules(
        &self,
        refinements: &Refinements,
        scalar: &ScalarType,
    ) -> Result<Vec<Expression>, TargetFailure> {
        let bounds = bounds_of(refinements);
        let pattern = refinements
            .pattern
            .as_ref()
            .map(|pattern| Expression::StringLiteral(pattern.normalized.clone()));

        match self.rules {
            RulesMode::Native => {
                let mut arguments =
                    length_arguments(refinements.min_length, refinements.max_length);

                for bound in &bounds {
                    arguments.push(named_argument(
                        bound.native_argument,
                        number(bound.value, scalar)?,
                    ));
                }

                if let Some(step) = &refinements.multiple_of {
                    arguments.push(named_argument("multiple_of", number(step, scalar)?));
                }

                if let Some(pattern) = pattern {
                    arguments.push(named_argument("pattern", pattern));
                }

                if arguments.is_empty() {
                    return Ok(Vec::new());
                }

                Ok(vec![call_with(
                    &format!("{PYDANTIC_ALIAS}.Field"),
                    arguments,
                )])
            }
            RulesMode::SeampactConsistent => {
                let mut rules = self.length_rules(refinements.min_length, refinements.max_length);

                if !bounds.is_empty() {
                    let arguments = bounds
                        .iter()
                        .map(|bound| {
                            named_argument(
                                bound.runtime_argument,
                                Expression::StringLiteral(bound.value.as_str().to_owned()),
                            )
                        })
                        .collect();

                    rules.push(call_with(&format!("{SEAMPACT_ALIAS}.bounds"), arguments));
                }

                if let Some(step) = &refinements.multiple_of {
                    rules.push(call(
                        &format!("{SEAMPACT_ALIAS}.multiple_of"),
                        vec![Expression::StringLiteral(step.as_str().to_owned())],
                    ));
                }

                if let Some(pattern) = pattern {
                    rules.push(call(&format!("{SEAMPACT_ALIAS}.pattern"), vec![pattern]));
                }

                Ok(rules)
            }
        }
    }

    fn length_rules(&self, minimum: Option<i64>, maximum: Option<i64>) -> Vec<Expression> {
        let arguments = length_arguments(minimum, maximum);

        if arguments.is_empty() {
            return Vec::new();
        }

        let helper = match self.rules {
            RulesMode::SeampactConsistent => format!("{SEAMPACT_ALIAS}.length"),
            RulesMode::Native => format!("{PYDANTIC_ALIAS}.Field"),
        };

        vec![call_with(&helper, arguments)]
    }

    fn refuse_other_schemas(&mut self) {
        let mut others: Vec<(&SchemaId, &seampact_ir::Schema)> = self.ir.schemas.iter().collect();

        others.sort_by(|left, right| left.0.as_str().cmp(right.0.as_str()));

        for (schema_id, schema) in others {
            let at = IrLocation::schema_location(schema_id.as_str());

            match KnownSchemaRef::try_from(schema) {
                Ok(KnownSchemaRef::Object(_)) => {}
                Ok(KnownSchemaRef::Map(_)) => {
                    self.refusals
                        .waiting("schema.map", "A map schema", &at, Delivery::Consumer);
                }
                Ok(KnownSchemaRef::Union(_)) => {
                    self.refusals.waiting(
                        "schema.union",
                        "A union schema",
                        &at,
                        Delivery::Consumer,
                    );
                }
                Err(_) => self
                    .refusals
                    .unknown_value(&at.below(&["kind"]), schema.tag()),
            }
        }
    }
}

/// `base` as `Annotated[base, metadata...]`, `base` alone without metadata.
fn annotated(base: TypeUse, metadata: Vec<Expression>) -> TypeUse {
    if metadata.is_empty() {
        return base;
    }

    TypeUse::WithMetadata {
        name: format!("{TYPING_ALIAS}.Annotated"),
        base: Box::new(base),
        metadata,
    }
}

// A numeric bound as the Python number of its scalar.
fn number(literal: &DecimalLiteral, scalar: &ScalarType) -> Result<Expression, TargetFailure> {
    Ok(Expression::Number(number_literal(
        literal.as_str(),
        scalar,
    )?))
}

fn length_arguments(minimum: Option<i64>, maximum: Option<i64>) -> Vec<Argument> {
    [("min_length", minimum), ("max_length", maximum)]
        .into_iter()
        .filter_map(|(key, value)| Some(named_argument(key, Expression::Integer(value?))))
        .collect()
}

// A numeric bound of a scalar: the `Field` argument that native rules write and the argument
// of the runtime's `bounds` validator.
struct Bound<'ir> {
    native_argument: &'static str,
    runtime_argument: &'static str,
    value: &'ir DecimalLiteral,
}

fn bounds_of(refinements: &Refinements) -> Vec<Bound<'_>> {
    [
        ("ge", "minimum", &refinements.minimum),
        ("le", "maximum", &refinements.maximum),
        ("gt", "exclusive_minimum", &refinements.exclusive_minimum),
        ("lt", "exclusive_maximum", &refinements.exclusive_maximum),
    ]
    .into_iter()
    .filter_map(|(native_argument, runtime_argument, value)| {
        Some(Bound {
            native_argument,
            runtime_argument,
            value: value.as_ref()?,
        })
    })
    .collect()
}

// The schema a type use names, through its array items.
fn referenced_schema(type_use: &IrTypeUse) -> Option<&SchemaId> {
    match KnownTypeUseRef::try_from(type_use).ok()? {
        KnownTypeUseRef::Ref(reference) => Some(&reference.schema),
        KnownTypeUseRef::Array(array) => referenced_schema(&array.items),
        KnownTypeUseRef::Scalar(_)
        | KnownTypeUseRef::Enum(_)
        | KnownTypeUseRef::Opaque(_)
        | KnownTypeUseRef::File(_) => None,
    }
}

// A sensitive property, or one whose scalar use is sensitive (docs/ir section 5).
fn is_sensitive(property: &Property) -> bool {
    property.sensitive
        || matches!(
            KnownTypeUseRef::try_from(&property.r#type),
            Ok(KnownTypeUseRef::Scalar(scalar)) if scalar.sensitive == Some(true)
        )
}
