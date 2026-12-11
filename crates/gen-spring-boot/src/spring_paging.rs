//! The paging forms of the spring-boot target (`PagingForms.kt`): the `springPage` lists of
//! `@seampact/pack-spring`, which take Spring Data's `Pageable`, and the page record of every other
//! style.
//!
//! The checks of a list's paging style and of its page templates are the shared plan's
//! (`seampact_plan::server_forms`); only the sort keys of a `springPage` list are checked here.

use seampact_code_model::{
    JAVA, RecordComponent, TypeUse as JavaTypeUse, java_classes, member_identifier_of,
};
use seampact_ir::{
    ContractIr, HandlerResultMember, Layer, ObjectSchema, Operation, Property, Response,
    ResponseShape, Schema, TypeUse,
};
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

use crate::java_file_names::{GeneratedType, JavaFileNames};
use crate::operation_types::page_item_type;
use crate::page_forms::PageForms;
use crate::schema_types::generated_record;
use crate::spring_layout::SpringLayout;

const SPRING_PAGE_STYLE: &str = "springPage";
const SPRING_PACK_NAME: &str = "@seampact/pack-spring";
const ITEMS_MEMBER: &str = "items";
const LIST: &str = "java.util.List";
const LONG: &str = "long";
const BOOLEAN: &str = "boolean";

/// The paging decisions of the spring-boot target over the api's IR.
#[derive(Debug, Clone, Copy)]
pub struct SpringPaging<'ir> {
    ir: &'ir ContractIr,
}

impl<'ir> SpringPaging<'ir> {
    /// The paging decisions over `ir`.
    #[must_use]
    pub const fn new(ir: &'ir ContractIr) -> Self {
        Self { ir }
    }

    /// Whether any kept operation of the api is a `springPage` list, so the Spring Data bridge is
    /// generated (`usesSpringPages`).
    #[must_use]
    pub fn uses_spring_pages(self, layout: &SpringLayout<'_>) -> bool {
        self.spring_page_lists(layout).next().is_some()
    }

    /// The kept operations that are `springPage` lists, in the IR's order.
    pub fn spring_page_lists<'layout>(
        &'layout self,
        layout: &'layout SpringLayout<'ir>,
    ) -> impl Iterator<Item = &'ir Operation> + 'layout {
        layout
            .kept()
            .operations
            .iter()
            .filter_map(|kept| self.ir.operations.get(kept.index))
            .filter(|operation| self.is_spring_page_list(operation))
    }

    /// The Java member each sort key of a `springPage` list names, the property Spring Data sorts
    /// the entity by: the item's member of that wire name, else the member a property of that name
    /// would take. `None` for a key that yields no Java name (`springSortProperties`).
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a malformed name.
    pub fn spring_sort_properties(
        self,
        operation: &Operation,
    ) -> Result<Vec<(String, Option<String>)>, TargetFailure> {
        let item_schema = self.page_item_schema(operation);
        let mut properties: Vec<(String, Option<String>)> = Vec::new();

        for sort_key in operation
            .paging
            .iter()
            .flat_map(|paging| paging.sort_keys.iter())
        {
            let property: Option<&Property> = item_schema.and_then(|schema| {
                schema
                    .properties
                    .iter()
                    .find(|property| property.name == sort_key.key)
            });
            let member = member_identifier_of(
                &JAVA,
                &sort_key.key,
                property.and_then(|property| property.code_name.as_ref()),
            )?;

            match properties.iter_mut().find(|(key, _)| *key == sort_key.key) {
                Some(existing) => existing.1 = member,
                None => properties.push((sort_key.key.clone(), member)),
            }
        }

        Ok(properties)
    }

    /// Refuses a sort key of a `springPage` list that yields no Java member name
    /// (`checkSpringSortKeys`).
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a malformed name.
    pub fn check_spring_sort_keys(
        self,
        operation: &Operation,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Result<(), TargetFailure> {
        if !self.is_spring_page_list(operation) {
            return Ok(());
        }

        let members = self.spring_sort_properties(operation)?;

        for (index, sort_key) in operation
            .paging
            .iter()
            .flat_map(|paging| paging.sort_keys.iter())
            .enumerate()
        {
            let named = members
                .iter()
                .any(|(key, member)| *key == sort_key.key && member.is_some());

            if !named {
                refusals.inconsistent(
                    "paging.sortKey.no-member",
                    &format!("The sort key '{}' yields no Java member name", sort_key.key),
                    &at.below(&["paging", "sortKeys"])
                        .at_index(index)
                        .below(&["key"]),
                );
            }
        }

        Ok(())
    }

    // The object schema of the item a page response carries.
    fn page_item_schema(self, operation: &Operation) -> Option<&'ir ObjectSchema> {
        let item = operation
            .responses
            .iter()
            .find(|response| response.shape == ResponseShape::Page)?
            .body
            .as_ref()?;
        let TypeUse::Ref(reference) = item else {
            return None;
        };

        let Some(Schema::Object(object)) = self.ir.schemas.get(reference.schema.as_str()) else {
            return None;
        };

        Some(object)
    }
}

impl PageForms for SpringPaging<'_> {
    // `isSpringPageList`.
    fn is_spring_page_list(&self, operation: &Operation) -> bool {
        let Some(style) = operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref())
            .and_then(|style| self.ir.pagings.get(style.as_str()))
        else {
            return false;
        };

        style.id.as_str() == SPRING_PAGE_STYLE
            && matches!(&style.origin.layer, Layer::Pack(name) if name.as_str() == SPRING_PACK_NAME)
    }

    // `pageRecord`: the items, then the members the style asks for beside them.
    fn page_record(
        &self,
        operation: &Operation,
        response: &Response,
        layout: &SpringLayout<'_>,
    ) -> Result<Option<GeneratedType>, TargetFailure> {
        if self.is_spring_page_list(operation) {
            return Ok(None);
        }

        let Some(style) = operation
            .paging
            .as_ref()
            .and_then(|paging| paging.style.as_ref())
            .and_then(|style| self.ir.pagings.get(style.as_str()))
        else {
            return Ok(None);
        };
        let (Some(body), Some(classes)) = (
            response.body.as_ref(),
            layout.operation(operation.id.as_str()),
        ) else {
            return Ok(None);
        };
        let mut names = JavaFileNames::new(layout, &classes.page);
        let item = page_item_type(body, &mut names)?;
        let list = names.name(LIST);
        let mut components = vec![RecordComponent::new(
            ITEMS_MEMBER,
            JavaTypeUse::Named {
                name: list,
                arguments: vec![item],
            },
        )];

        for member in &style.handler_result {
            let type_use = match member {
                HandlerResultMember::NextCursor | HandlerResultMember::PreviousCursor => {
                    JavaTypeUse::Named {
                        name: names.name(java_classes::OPTIONAL),
                        arguments: vec![JavaTypeUse::named(java_classes::STRING)],
                    }
                }
                HandlerResultMember::Total => JavaTypeUse::named(LONG),
                HandlerResultMember::More | HandlerResultMember::Complete => {
                    JavaTypeUse::named(BOOLEAN)
                }
                HandlerResultMember::NextSince => JavaTypeUse::named(java_classes::STRING),
                HandlerResultMember::Unknown(_) => continue,
            };

            components.push(RecordComponent::new(member.as_str(), type_use));
        }

        let record = generated_record(&classes.page, &components, &mut names);

        Ok(Some(names.finish(record)))
    }
}
