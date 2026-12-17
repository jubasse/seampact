//! The controller interface of each resource (`EndpointsTypes.php`, `handlers: perResource`):
//! one method per operation, taking its `FormRequest`, returning its result and declaring the
//! exception of every code it lists.

use indexmap::IndexMap;
use seampact_code_model::{
    Declaration, Member, PHP_LARAVEL, PhpClassFile, TypeUse, Visibility, doc_comment_of, doc_lines,
    interface_declaration, method, parameter,
};
use seampact_ir::ContractIr;
use seampact_plan::server_forms::KeptForms;
use seampact_target::TargetFailure;

use crate::php::names::LaravelNames;

const INTERFACE_DOC: &str = "The handlers a controller implements; each returns a declared success or error, or throws a declared error.";
const REQUEST_PARAMETER: &str = "request";

/// The endpoints interface of each resource the kept operations belong to, in the order the
/// resources first appear, each with the file that claimed its names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a kept operation with no `FormRequest` name.
pub(crate) fn endpoints_declarations(
    ir: &ContractIr,
    kept: &KeptForms,
    names: &LaravelNames,
) -> Result<Vec<(PhpClassFile, Declaration)>, TargetFailure> {
    let mut interfaces: IndexMap<String, (PhpClassFile, Declaration)> = IndexMap::new();

    for kept_operation in &kept.operations {
        let (Some(operation), Some(operation_names)) = (
            ir.operations.get(kept_operation.index),
            names.layout.operation(kept_operation.operation_id.as_str()),
        ) else {
            continue;
        };

        let (file, declaration) = interfaces
            .entry(operation_names.endpoints.clone())
            .or_insert_with(|| {
                let file = PhpClassFile::new(&PHP_LARAVEL, &operation_names.endpoints);
                let declaration =
                    interface_declaration(file.short_name(), vec![INTERFACE_DOC.to_owned()]);

                (file, declaration)
            });
        let request = names.request(operation.id.as_str())?;
        let parameter_type = TypeUse::named(&file.type_name(request));
        let returns = TypeUse::named(&file.type_name(&operation_names.result));
        let mut doc = doc_lines(&doc_comment_of(
            Some(&operation.docs),
            &format!("Operation '{}'.", operation.id),
        ));
        let mut thrown: Vec<String> = Vec::new();

        for error in &operation.errors {
            let Some(exception) = names.layout.error_class(error.code.as_str()) else {
                continue;
            };

            if !thrown.iter().any(|known| known == exception) {
                thrown.push(exception.to_owned());
                doc.push(format!("@throws {}", file.name(exception)));
            }
        }

        declaration.members.push(Member::Method(method(
            &operation_names.method,
            Visibility::Public,
            doc,
            vec![parameter(REQUEST_PARAMETER, Some(parameter_type))],
            Some(returns),
            None,
        )));
    }

    Ok(interfaces.into_values().collect())
}
