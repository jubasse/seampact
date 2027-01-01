//! The values the hooks are asked with: the bucket, the path parameters, the scope ids, the members of the principal and
//! the proofs, each checked before a hook reads it.

use seampact_code_model::{is_nullable, principal_schema};
use seampact_diagnostics::InternalError;
use seampact_ir::{Access, Schema, TypeUse, ValueSource, ValueSourceIn};
use seampact_plan::server_forms::Delivery;
use seampact_target::IrLocation;

use crate::checks_module::EarlyMember;
use crate::go_file::GoImports;
use crate::go_literal::string_literal;
use crate::go_types::GoTypes;
use crate::go_value::one_line_value;
use crate::steps_module::access_steps::{AccessSteps, Given, Moment, Variable};
use crate::steps_module::nameless;
use crate::value_walk::VALUE;

impl AccessSteps<'_, '_> {
    /// The bucket `id`, with the key of this request, written before it; none when a source of its key is refused.
    pub(super) fn bucket(
        &mut self,
        id: &str,
        at: &IrLocation,
    ) -> Result<Option<Given>, InternalError> {
        let bucket = self
            .ir
            .buckets
            .get(id)
            .ok_or_else(|| InternalError::new(format!("the bucket '{id}' is not declared")))?;
        let mut arguments = vec![string_literal(id)];

        for source in &bucket.key {
            let Some(value) = self.source_value("bucket.key", source, &at.below(&["bucket"]))?
            else {
                return Ok(None);
            };

            arguments.push(value.text);
        }

        self.assign(
            "bucketKey",
            &format!("x.ThrottleKey({})", arguments.join(", ")),
        );
        self.stop_on_error();

        let mut fields = vec![
            ("ID".to_owned(), string_literal(id)),
            ("Key".to_owned(), "bucketKey".to_owned()),
        ];

        if let Some(limit) = bucket.limit {
            fields.push(("Limit".to_owned(), limit.to_string()));
        }

        if let Some(window) = bucket.window_ms {
            self.imports.standard("time");
            fields.push(("Window".to_owned(), format!("{window} * time.Millisecond")));
        }

        Ok(Some(Given::held(one_line_value(
            "seampact.ThrottleBucket",
            &fields,
        ))))
    }

    /// The value `source` names, checked before it is read; none when this library reads none there, refused as `form`.
    pub(super) fn source_value(
        &mut self,
        form: &str,
        source: &ValueSource,
        at: &IrLocation,
    ) -> Result<Option<Given>, InternalError> {
        let name = source.name.as_deref().unwrap_or_default();
        let value = match &source.r#in {
            ValueSourceIn::Path => Some(self.path_value(name)?),
            ValueSourceIn::Scope => self.scope_id(name)?,
            ValueSourceIn::Principal => self.principal_member(name)?,
            // The request is not validated yet, so these are not checked.
            ValueSourceIn::Query
            | ValueSourceIn::Header
            | ValueSourceIn::Body
            | ValueSourceIn::HolderField
            | ValueSourceIn::Host
            | ValueSourceIn::Subdomain
            | ValueSourceIn::Address
            | ValueSourceIn::Resolver => None,
            ValueSourceIn::Unknown(unknown) => {
                self.refusals
                    .unknown_value(&at.below(&["in"]), unknown.as_str());

                return Ok(None);
            }
        };

        if value.is_none() {
            self.refusals.waiting(
                form,
                &format!("A value read from '{name}' of '{}' for a hook", source.r#in),
                &at.below(&["in"]),
                Delivery::Consumer,
            );
        }

        Ok(value)
    }

    /// The checked id of the scope `id`; none when the operation has no such scope in its path.
    fn scope_id(&mut self, id: &str) -> Result<Option<Given>, InternalError> {
        let source = self
            .operation
            .scopes
            .iter()
            .find(|scope| scope.scope.as_str() == id)
            .map(|scope| &scope.source)
            .filter(|source| source.r#in == ValueSourceIn::Path);
        let Some(name) = source.and_then(|source| source.name.as_deref()) else {
            return Ok(None);
        };

        self.path_value(name).map(Some)
    }

    /// The member `name` of the principal; none when a caller may have no value for it.
    fn principal_member(&mut self, name: &str) -> Result<Option<Given>, InternalError> {
        // The principal of an optional access may be absent.
        let Access::Identity(access) = &self.operation.access else {
            return Ok(None);
        };
        let Some(schema) = principal_schema(self.ir, &access.identity) else {
            return Ok(None);
        };
        let Some(Schema::Object(principal)) = self.ir.schemas.get(schema.as_str()) else {
            return Ok(None);
        };
        let Some(property) = principal.properties.iter().find(|property| {
            property.name == name
                && !property.optional
                && property.default.is_none()
                && !is_nullable(&property.r#type)
        }) else {
            return Ok(None);
        };
        let field = self
            .names
            .fields
            .get(schema.as_str())
            .and_then(|fields| fields.get(name))
            .ok_or_else(|| nameless("member", name))?;

        Ok(Some(self.input_member(
            format!("{VALUE}.Principal.{field}"),
            &property.r#type,
        )))
    }

    /// The member `place` of the input, of the type `type_use`.
    fn input_member(&mut self, place: String, type_use: &TypeUse) -> Given {
        // The type is only compared: the file does not name it.
        let type_text = GoTypes::beside_schemas(self.ir, self.names, self.schemas_path).type_text(
            type_use,
            &self.at,
            &mut GoImports::default(),
            self.refusals,
        );

        Given {
            type_text: Some(type_text),
            ..Given::held(place)
        }
    }

    /// The path parameter `name`: a variable, checked where it is first needed, or the member of a checked input.
    pub(super) fn path_value(&mut self, name: &str) -> Result<Given, InternalError> {
        let field = self
            .operation_names
            .path
            .as_ref()
            .and_then(|path| path.fields.get(name))
            .ok_or_else(|| nameless("path parameter", name))?;

        if self.moment == Moment::InputChecked {
            let param = self
                .operation
                .params
                .path
                .iter()
                .find(|param| param.name == name)
                .ok_or_else(|| nameless("path parameter", name))?;

            return Ok(self.input_member(format!("{VALUE}.Path.{field}"), &param.r#type));
        }

        let variable = format!("path{field}");

        if let Some(checked) = self.declared.iter().find(|each| each.name == variable) {
            return Ok(Given::typed(checked.clone()));
        }

        self.early_value(EarlyMember::Path(name), variable)
            .map(Given::typed)
    }

    /// Writes the check of `member`, whose issues alone answer the request, and keeps its value in `variable`.
    ///
    /// The handler reads its own value once the whole request is checked.
    pub(super) fn early_value(
        &mut self,
        member: EarlyMember<'_>,
        variable: String,
    ) -> Result<Variable, InternalError> {
        let check =
            self.reads
                .early_check(self.index, member, &variable, self.imports, self.refusals)?;

        self.body.blank_line();

        if !self.is_declared("issues") {
            self.body.line("issues := new(seampact.Issues)");
            self.declare("issues");
        }

        self.body
            .line(&format!("var {variable} {}", check.type_text));
        self.body.blank_line();
        self.body.line(&check.statements);
        self.body.blank_line();
        self.body.block("if issues.Any()", |refused| {
            refused.line("return x.Invalid(issues)");
        });
        self.body.blank_line();

        let checked = Variable {
            name: variable,
            type_text: check.type_text,
        };

        self.declared.push(checked.clone());

        Ok(checked)
    }
}
