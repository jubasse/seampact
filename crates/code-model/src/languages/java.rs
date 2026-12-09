//! The Java rules, type mapping and the parts only Java has: the classes the Spring Boot code
//! names, the member types with their validation annotations, the record components and the
//! imports of one file.

pub mod java_classes;
mod java_file;
mod java_types;
mod record_components;
mod rules;

pub use java_file::JavaFile;
pub use java_types::{JAVA_TYPES, JavaTypeMapper, Presence, boxed, is_decimal};
pub use record_components::{RecordComponent, record_members, redacted_to_string};
pub use rules::JAVA;
