//! The Go type of each use of a contract's types.

use std::collections::HashSet;

use seampact_code_model::is_nullable;
use seampact_ir::{
    ContractIr, KnownSchemaRef, KnownTypeUseRef, Param, Property, ScalarType, ScalarTypeUse,
    SchemaId, TypeUse,
};
use seampact_plan::refusal_code::{ENUM_UNDECLARED, SCHEMA_UNDECLARED};
use seampact_plan::server_forms::{Delivery, FORMAT_DATE_TIME, Refusals};
use seampact_target::IrLocation;

use crate::go_file::GoImports;
use crate::go_names::GoNames;
use crate::schemas_module::SCHEMAS_PACKAGE;

/// The import path of the runtime every generated package calls.
pub const RUNTIME_PACKAGE: &str = "github.com/jubasse/seampact/go/seampact/v2";
pub(crate) const JSON_TEXT_PACKAGE: &str = "encoding/json/jsontext";
const TIME_PACKAGE: &str = "time";
const TEXT: &str = "string";
const TIME: &str = "time.Time";
const OPAQUE: &str = "jsontext.Value";
/// The number formats a contract sends as text, which a plain `string` would leave unchecked.
const WIDE_FORMATS: [&str; 2] = ["int64", "decimal"];
/// The refusal code of an object no finite JSON can write.
const ENDLESS_CODE: &str = "schema.recursion.endless";

/// The types of an api, as the generated files name them.
#[derive(Debug, Clone, Copy)]
pub struct GoTypes<'run> {
    ir: &'run ContractIr,
    names: &'run GoNames,
    /// The import path of the package `schemas`, for a file of another package.
    schemas_path: Option<&'run str>,
}

/// What the zero value of a Go type can stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nil {
    /// The type has no nil: a pointer adds it.
    Never,
    /// A nil list is absent, but it is written `[]`: only a pointer adds `null`.
    Absent,
    /// A nil interface or JSON text is absent, or `null` where the member is required.
    AbsentOrNull,
}

/// How Go holds a value of a contract's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// The value itself, always there.
    Value,
    /// The value itself, whose nil stands for an absent value or for `null`.
    NilValue,
    /// A pointer, nil when the value is absent or `null`.
    Pointer,
    /// A `seampact.Optional`.
    Optional,
    /// A `seampact.Optional` of a pointer.
    OptionalPointer,
}

/// The type of a member and the option of its `json` tag that leaves it out when absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberType {
    pub(crate) type_text: String,
    pub(crate) absent_option: Option<&'static str>,
}

impl<'run> GoTypes<'run> {
    /// The types of `ir`, under `names`, as the package `schemas` names them.
    #[must_use]
    pub const fn new(ir: &'run ContractIr, names: &'run GoNames) -> Self {
        Self {
            ir,
            names,
            schemas_path: None,
        }
    }

    /// The types of `ir`, under `names`, as a package that imports `schemas` from `schemas_path` names them.
    #[must_use]
    pub const fn beside_schemas(
        ir: &'run ContractIr,
        names: &'run GoNames,
        schemas_path: &'run str,
    ) -> Self {
        Self {
            ir,
            names,
            schemas_path: Some(schemas_path),
        }
    }

    /// The type of `type_use`, a pointer when it may be `null` and has no nil of its own.
    ///
    /// The packages it names are added to `imports`. A form this library does not write is refused at `at`, and typed
    /// as text.
    pub fn type_text(
        self,
        type_use: &TypeUse,
        at: &IrLocation,
        imports: &mut GoImports,
        refusals: &mut Refusals,
    ) -> String {
        let plain = self.plain_type(type_use, at, imports, refusals);

        if self.item_shape(type_use) == Shape::Pointer {
            return format!("*{plain}");
        }

        plain
    }

    /// The type of a value of `type_use` that may be missing: nil is its absence.
    pub(crate) fn optional_type(
        self,
        type_use: &TypeUse,
        at: &IrLocation,
        imports: &mut GoImports,
        refusals: &mut Refusals,
    ) -> String {
        let plain = self.plain_type(type_use, at, imports, refusals);

        if self.nil_of(type_use) == Nil::Never {
            return format!("*{plain}");
        }

        plain
    }

    /// The type of the member `property` of the object `owner`, according to its presence.
    pub(crate) fn member_type(
        self,
        owner: &SchemaId,
        property: &Property,
        at: &IrLocation,
        imports: &mut GoImports,
        refusals: &mut Refusals,
    ) -> MemberType {
        let plain = self.plain_type(&property.r#type, at, imports, refusals);
        let shape = self.member_shape(owner, property);
        let presence = Presence::of(property);

        if presence == Presence::Required
            && self.leads_back(property, owner, |presence| presence == Presence::Required)
        {
            refusals.add(
                ENDLESS_CODE,
                "The member leads back to its own object through required members alone, so \
                 no JSON satisfies it and Go has no type for it."
                    .to_owned(),
                "Make one of these members optional, nullable or a list.",
                at,
            );
        }

        held_type(&plain, shape, presence, imports)
    }

    /// The type of the parameter `param`, according to its presence.
    pub(crate) fn param_type(
        self,
        param: &Param,
        at: &IrLocation,
        imports: &mut GoImports,
        refusals: &mut Refusals,
    ) -> MemberType {
        let plain = self.plain_type(&param.r#type, at, imports, refusals);

        held_type(
            &plain,
            self.param_shape(param),
            Presence::of_param(param),
            imports,
        )
    }

    /// How a field holds the parameter `param`.
    pub(crate) fn param_shape(self, param: &Param) -> Shape {
        self.shape_under(Presence::of_param(param), &param.r#type, || false)
    }

    /// How a field holds the member `property` of the object `owner`.
    pub(crate) fn member_shape(self, owner: &SchemaId, property: &Property) -> Shape {
        self.shape_under(Presence::of(property), &property.r#type, || {
            self.leads_back(property, owner, Presence::holds_its_value)
        })
    }

    /// How a field holds a value of `type_use` under `presence`; `is_endless` tells whether it leads back to its
    /// struct.
    fn shape_under(
        self,
        presence: Presence,
        type_use: &TypeUse,
        is_endless: impl FnOnce() -> bool,
    ) -> Shape {
        let nil = self.nil_of(type_use);

        match presence {
            Presence::Required => Shape::Value,
            Presence::Nullable if nil == Nil::AbsentOrNull => Shape::NilValue,
            Presence::Optional if nil != Nil::Never => Shape::NilValue,
            Presence::Nullable | Presence::Optional => Shape::Pointer,
            // A struct cannot hold itself: the pointer gives it a size.
            Presence::OptionalNullable if is_endless() => Shape::OptionalPointer,
            Presence::OptionalNullable => Shape::Optional,
        }
    }

    /// How a list or a variable holds a value of `type_use`.
    pub(crate) fn item_shape(self, type_use: &TypeUse) -> Shape {
        if !is_nullable(type_use) {
            return Shape::Value;
        }

        if self.nil_of(type_use) == Nil::AbsentOrNull {
            Shape::NilValue
        } else {
            Shape::Pointer
        }
    }

    /// The type of the schema `id`.
    pub(crate) fn schema_type(self, id: &str, at: &IrLocation, refusals: &mut Refusals) -> String {
        if !self.ir.schemas.contains_key(id) {
            refusals.inconsistent(
                SCHEMA_UNDECLARED,
                &format!("The schema '{id}' is not declared"),
                at,
            );
        }

        named(self.names.schema_types.get(id))
    }

    /// The type `name` of the package `schemas`, as the file names it.
    fn of_schemas(self, name: String, imports: &mut GoImports) -> String {
        let Some(schemas_path) = self.schemas_path else {
            return name;
        };

        imports.module(schemas_path);

        format!("{SCHEMAS_PACKAGE}.{name}")
    }

    /// The type of `type_use` when it is not `null`.
    pub(crate) fn plain_type(
        self,
        type_use: &TypeUse,
        at: &IrLocation,
        imports: &mut GoImports,
        refusals: &mut Refusals,
    ) -> String {
        let Ok(known) = KnownTypeUseRef::try_from(type_use) else {
            refusals.unknown_value(&at.below(&["kind"]), type_use.tag());

            return TEXT.to_owned();
        };

        match known {
            KnownTypeUseRef::Scalar(scalar) => {
                scalar_type(scalar, at, imports, refusals).to_owned()
            }
            KnownTypeUseRef::Enum(enumeration) => {
                let id = enumeration.r#enum.as_str();

                if !self.ir.enums.contains_key(id) {
                    refusals.inconsistent(
                        ENUM_UNDECLARED,
                        &format!("The enum '{id}' is not declared"),
                        at,
                    );
                }

                self.of_schemas(named(self.names.enum_types.get(id)), imports)
            }
            KnownTypeUseRef::Ref(reference) => {
                let name = self.schema_type(reference.schema.as_str(), at, refusals);

                self.of_schemas(name, imports)
            }
            KnownTypeUseRef::Array(array) => {
                let items = self.type_text(&array.items, &at.below(&["items"]), imports, refusals);

                format!("[]{items}")
            }
            KnownTypeUseRef::Opaque(_) => {
                imports.standard(JSON_TEXT_PACKAGE);

                OPAQUE.to_owned()
            }
            KnownTypeUseRef::File(_) => {
                refusals.waiting("type.file", "A file value", at, Delivery::Consumer);

                TEXT.to_owned()
            }
        }
    }

    fn nil_of(self, type_use: &TypeUse) -> Nil {
        match type_use {
            TypeUse::Array(_) => Nil::Absent,
            TypeUse::Opaque(_) => Nil::AbsentOrNull,
            TypeUse::Ref(reference) => match self.schema(reference.schema.as_str()) {
                Some(KnownSchemaRef::Union(_)) => Nil::AbsentOrNull,
                _ => Nil::Never,
            },
            _ => Nil::Never,
        }
    }

    /// Whether the member's own value leads back to `owner`, the object that has it, through the members `follows`
    /// keeps. A list, a pointer and the interface of a union end the way.
    fn leads_back(
        self,
        property: &Property,
        owner: &SchemaId,
        follows: impl Fn(Presence) -> bool,
    ) -> bool {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut pending: Vec<&str> = referred_schema(property).into_iter().collect();

        while let Some(schema_id) = pending.pop() {
            if schema_id == owner.as_str() {
                return true;
            }

            if !seen.insert(schema_id) {
                continue;
            }

            if let Some(KnownSchemaRef::Object(object)) = self.schema(schema_id) {
                let held = object
                    .properties
                    .iter()
                    .filter(|member| follows(Presence::of(member)))
                    .filter_map(referred_schema);

                pending.extend(held);
            }
        }

        false
    }

    fn schema(self, id: &str) -> Option<KnownSchemaRef<'run>> {
        KnownSchemaRef::try_from(self.ir.schemas.get(id)?).ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Presence {
    Required,
    Optional,
    Nullable,
    OptionalNullable,
}

impl Presence {
    fn of(property: &Property) -> Self {
        Self::new(
            property.optional,
            property.nullable || is_nullable(&property.r#type),
        )
    }

    fn of_param(param: &Param) -> Self {
        Self::new(!param.required, is_nullable(&param.r#type))
    }

    const fn new(is_optional: bool, is_nullable: bool) -> Self {
        match (is_optional, is_nullable) {
            (false, false) => Self::Required,
            (true, false) => Self::Optional,
            (false, true) => Self::Nullable,
            (true, true) => Self::OptionalNullable,
        }
    }

    /// Whether the struct holds the value of such a member itself, not a pointer to it.
    fn holds_its_value(self) -> bool {
        matches!(self, Self::Required | Self::OptionalNullable)
    }
}

/// The type of a field that holds a value of the type `plain` as `shape`.
fn held_type(plain: &str, shape: Shape, presence: Presence, imports: &mut GoImports) -> MemberType {
    if matches!(shape, Shape::Optional | Shape::OptionalPointer) {
        imports.module(RUNTIME_PACKAGE);
    }

    MemberType {
        type_text: match shape {
            Shape::Value | Shape::NilValue => plain.to_owned(),
            Shape::Pointer => format!("*{plain}"),
            Shape::Optional => format!("seampact.Optional[{plain}]"),
            Shape::OptionalPointer => format!("seampact.Optional[*{plain}]"),
        },
        absent_option: match presence {
            Presence::Required | Presence::Nullable => None,
            // `omitzero` asks the time itself, and would leave out a pointer to the first instant of the year 1.
            Presence::Optional if plain == TIME => Some("omitempty"),
            Presence::Optional | Presence::OptionalNullable => Some("omitzero"),
        },
    }
}

/// The name of a type, or text for one whose name was refused.
fn named(type_name: Option<&String>) -> String {
    type_name.map_or_else(|| TEXT.to_owned(), Clone::clone)
}

fn referred_schema(property: &Property) -> Option<&str> {
    match &property.r#type {
        TypeUse::Ref(reference) => Some(reference.schema.as_str()),
        _ => None,
    }
}

fn scalar_type(
    scalar: &ScalarTypeUse,
    at: &IrLocation,
    imports: &mut GoImports,
    refusals: &mut Refusals,
) -> &'static str {
    let format = scalar.format.as_deref();

    if let Some(format) = format
        && WIDE_FORMATS.contains(&format)
    {
        refusals.waiting(
            "format.wide",
            &format!("The format '{format}'"),
            &at.below(&["format"]),
            Delivery::AfterOneZero,
        );
    }

    if scalar.content.is_some() {
        refusals.waiting(
            "scalar.content",
            "A JSON string content",
            &at.below(&["content"]),
            Delivery::AfterOneZero,
        );
    }

    match &scalar.r#type {
        ScalarType::String if format == Some(FORMAT_DATE_TIME) => {
            imports.standard(TIME_PACKAGE);

            TIME
        }
        ScalarType::String => TEXT,
        ScalarType::Integer => "int64",
        ScalarType::Number => "float64",
        ScalarType::Boolean => "bool",
        ScalarType::Unknown(unknown) => {
            refusals.unknown_value(&at.below(&["type"]), unknown.as_str());

            TEXT
        }
    }
}
