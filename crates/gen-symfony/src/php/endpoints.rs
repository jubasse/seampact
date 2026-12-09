//! The controller interfaces in their Symfony form (`EndpointsInterfaces.php`): one per resource,
//! each method taking the operation's input, which the value resolver hands over, and returning
//! its result; the errors it may throw are declared with `@throws`.

use indexmap::IndexMap;
use seampact_code_model::{
    Declaration, Member, PHP, PhpClassFile, TypeUse, Visibility, doc_lines, interface_declaration,
    method, parameter,
};

use crate::php::names::{PlacedOperation, SymfonyNames};

const INTERFACE_DOC: &str = "The handlers a controller service implements, each method marked with the SeampactOperation\nattribute of its operation; each returns a declared success or error, or throws a declared error.";
const INPUT_PARAMETER: &str = "input";

/// The endpoints interface of each resource the kept operations belong to, in the order the
/// resources first appear, each with the file that claimed its names.
///
pub(crate) fn endpoints_declarations(
    names: &SymfonyNames,
    operations: &[PlacedOperation<'_>],
) -> Vec<(PhpClassFile, Declaration)> {
    let mut interfaces: IndexMap<String, (PhpClassFile, Declaration)> = IndexMap::new();

    for placed in operations {
        let operation = placed.operation;
        let Some(operation_names) = names.layout.operation(operation.id.as_str()) else {
            continue;
        };
        let (file, declaration) = interfaces
            .entry(operation_names.endpoints.clone())
            .or_insert_with(|| {
                let file = PhpClassFile::new(&PHP, &operation_names.endpoints);
                let declaration =
                    interface_declaration(file.short_name(), doc_lines(INTERFACE_DOC));

                (file, declaration)
            });
        let returns = TypeUse::named(&file.type_name(&operation_names.result));
        let input = TypeUse::named(&file.type_name(&operation_names.input));
        let mut doc = vec![format!("Operation '{}'.", operation.id)];
        let mut thrown: Vec<&str> = Vec::new();

        for error in &operation.errors {
            let Some(exception) = names.layout.error_class(error.code.as_str()) else {
                continue;
            };

            if !thrown.contains(&exception) {
                thrown.push(exception);
                doc.push(format!("@throws {}", file.name(exception)));
            }
        }

        declaration.members.push(Member::Method(method(
            &operation_names.method,
            Visibility::Public,
            doc,
            vec![parameter(INPUT_PARAMETER, Some(input))],
            Some(returns),
            None,
        )));
    }

    interfaces.into_values().collect()
}
