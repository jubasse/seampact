//! The `spring-boot` target: per api, the records of the schemas and operations, the sealed
//! results, the exceptions, the endpoints interfaces, the composed annotations, the Spring
//! Security beans and the contract table, printed through the Java rules of the code model.

mod contract_exceptions;
mod contract_table;
mod handler_types;
mod java_declarations;
mod java_file_names;
mod member_names;
mod operation_types;
mod page_forms;
mod schema_types;
mod security_types;
mod spring_layout;
mod spring_pattern;
mod springdoc_forms;

pub use contract_exceptions::{contract_exception, contract_exception_base};
pub use contract_table::{ContractTableSettings, contract_table_type, fingerprint_headers};
pub use handler_types::{composed_annotation, endpoints_types};
pub use java_file_names::{GeneratedType, JavaFileNames};
pub use member_names::MemberNames;
pub use operation_types::{ETAG_DERIVATION, OperationTypes, page_item_type};
pub use page_forms::{PAGEABLE_COMPONENT, PageForms};
pub use schema_types::{enum_type, generated_record, object_record, redaction_type};
pub use security_types::{
    SECURITY_REFUSALS, SpringSecurityMode, security_configuration_class, security_matchers_class,
    security_types,
};
pub use spring_layout::{
    ApiClasses, IdentityRequestClasses, OperationClasses, Packages, RUNTIME_PACKAGE, SpringLayout,
    runtime_class,
};
pub use spring_pattern::spring_pattern;
pub use springdoc_forms::SpringdocForms;
