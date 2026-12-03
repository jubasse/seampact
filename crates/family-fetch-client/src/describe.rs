//! The `client` descriptor the front targets read, and the name of each operation's method.

use indexmap::IndexMap;
use seampact_diagnostics::InternalError;
use seampact_family_typescript::type_script_identifier;
use seampact_ir::{ContractIr, Operation};
use seampact_naming::{Role, derive_name};
use seampact_target::{
    ClientDescriptor, ClientExports, ClientOperationExports, Descriptor, DescriptorSet, ExportRef,
    LinkStyle, TargetFailure,
};

use crate::client_module::INDEX_MODULE;
use crate::options::FetchClientOptions;

/// The client's public names, all read from the api's index module.
fn client_exports() -> ClientExports {
    let index_export = |name: &str| ExportRef {
        module: INDEX_MODULE.to_owned(),
        export: name.to_owned(),
    };

    ClientExports {
        createClient: index_export("createClient"),
        Client: index_export("Client"),
        ContractError: index_export("ContractError"),
        CallOptions: index_export("CallOptions"),
    }
}

/// The `client` descriptor: the exports a front target imports, the client's error style, and the
/// method of each operation. What the client refuses, its generate reports.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for an operation name the naming rules cannot derive.
pub fn describe_client(
    ir: &ContractIr,
    options: &FetchClientOptions,
) -> Result<DescriptorSet, TargetFailure> {
    let mut operations: IndexMap<String, ClientOperationExports> = IndexMap::new();

    for operation in &ir.operations {
        operations.insert(
            operation.id.as_str().to_owned(),
            ClientOperationExports {
                method: client_method_name(operation)?,
            },
        );
    }

    Ok(DescriptorSet {
        client: Some(Descriptor::Client(ClientDescriptor {
            style: LinkStyle::Fetch,
            error_style: options.error_style,
            exports: client_exports(),
            operations,
        })),
        ..DescriptorSet::default()
    })
}

/// The member of `Client` that calls the operation.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the naming rules cannot derive.
pub fn client_method_name(operation: &Operation) -> Result<String, TargetFailure> {
    let derived = derive_name(&operation.name.segments, Role::Operation, None)
        .map_err(|error| InternalError::new(error.to_string()))?;

    type_script_identifier(&derived)
}
