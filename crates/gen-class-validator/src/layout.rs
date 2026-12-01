//! The names the class-validator target writes beside the shared validators layout: the DTO
//! modules, the copied runtime modules and the class names.

use seampact_diagnostics::InternalError;
use seampact_family_validators::NamespaceImport;
use seampact_plan::SchemaDirection;
use seampact_target::{LinkStyle, TargetFailure};

/// The style of the `validators` link: every export is a Standard Schema adapter over a DTO
/// class, beside the DTO modules and the copied runtime.
pub const CLASS_VALIDATOR_STYLE: LinkStyle = LinkStyle::ClassValidator;

/// A module the generated code imports whole, under a namespace.
#[derive(Debug, Clone, Copy)]
pub struct NamedImport {
    /// The namespace the module is imported under.
    pub name: &'static str,
    /// The module path, without extension.
    pub module: &'static str,
}

impl NamedImport {
    /// The import as a module source lists it.
    #[must_use]
    pub fn namespace(self) -> NamespaceImport {
        NamespaceImport {
            name: self.name.to_owned(),
            module: self.module.to_owned(),
        }
    }
}

/// The copied runtime modules a generated module imports, each under a namespace no generated
/// name can take: generated exports end in `Dto` or `Schema`.
pub const CONSTRAINTS_IMPORT: NamedImport = NamedImport {
    name: "contract",
    module: "constraints",
};

/// The Standard Schema adapter module of the copied runtime.
pub const ADAPTER_IMPORT: NamedImport = NamedImport {
    name: "adapter",
    module: "class-validator-schema",
};

const VALIDATOR_SUFFIX: &str = "Schema";
const OPERATION_VALIDATOR_SUFFIX: &str = "InputSchema";
const DTO_SUFFIX: &str = "Dto";

/// The module of the DTO classes of `direction`.
#[must_use]
pub const fn dto_module(direction: SchemaDirection) -> &'static str {
    match direction {
        SchemaDirection::Input => "dtos/input",
        SchemaDirection::Output => "dtos/output",
    }
}

/// The index namespace of the DTO module of `direction`: the two modules export the same
/// `<TypeName>Dto` names, so the index groups each under its direction.
#[must_use]
pub const fn dto_namespace(direction: SchemaDirection) -> &'static str {
    match direction {
        SchemaDirection::Input => "inputDtos",
        SchemaDirection::Output => "outputDtos",
    }
}

/// The input DTO module, imported by the operation input module.
#[must_use]
pub const fn input_dtos_import() -> NamedImport {
    NamedImport {
        name: dto_namespace(SchemaDirection::Input),
        module: dto_module(SchemaDirection::Input),
    }
}

/// `TaskSchema` validates through `TaskDto`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the name does not end in `Schema`.
pub fn dto_class_name(validator_export_name: &str) -> Result<String, TargetFailure> {
    Ok(format!(
        "{}{DTO_SUFFIX}",
        without_suffix(validator_export_name, VALIDATOR_SUFFIX)?
    ))
}

/// `GetTaskInputSchema` validates through `GetTaskRequestDto`, its parts through
/// `GetTaskRequest<Part>Dto`; `part` is empty for the whole request.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when the name does not end in `InputSchema`.
pub fn request_class_name(
    operation_export_name: &str,
    part: &str,
) -> Result<String, TargetFailure> {
    Ok(format!(
        "{}Request{part}{DTO_SUFFIX}",
        without_suffix(operation_export_name, OPERATION_VALIDATOR_SUFFIX)?
    ))
}

fn without_suffix<'name>(name: &'name str, suffix: &str) -> Result<&'name str, TargetFailure> {
    name.strip_suffix(suffix).ok_or_else(|| {
        InternalError::new(format!(
            "codegen-class-validator: the planned validator name '{name}' does not end in '{suffix}'."
        ))
        .into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_name_replaces_the_validator_suffix() {
        assert_eq!(
            dto_class_name("TaskSchema").ok().as_deref(),
            Some("TaskDto")
        );
        assert_eq!(
            request_class_name("GetTaskInputSchema", "").ok().as_deref(),
            Some("GetTaskRequestDto")
        );
        assert_eq!(
            request_class_name("GetTaskInputSchema", "Query")
                .ok()
                .as_deref(),
            Some("GetTaskRequestQueryDto")
        );
    }

    #[test]
    fn a_name_without_the_suffix_is_an_internal_failure() {
        assert!(matches!(
            dto_class_name("Task"),
            Err(TargetFailure::Internal(_))
        ));
        assert!(matches!(
            request_class_name("GetTaskSchema", ""),
            Err(TargetFailure::Internal(_))
        ));
    }
}
