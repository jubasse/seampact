//! Where a generated form comes from in the IR.

use seampact_ir::OperationId;
use seampact_json::escape_pointer;

/// Where a generated form comes from in the IR: a JSON Pointer, and the operation it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IrLocation {
    /// The JSON Pointer of the member.
    pub member: String,
    /// The operation the member belongs to, if any.
    pub operation: Option<OperationId>,
}

impl IrLocation {
    /// The location of the document root, below which a format or a scheme is addressed.
    #[must_use]
    pub fn root() -> Self {
        Self {
            member: String::new(),
            operation: None,
        }
    }

    /// The location of the schema `schema_id`: `/schemas/<schema id>`.
    #[must_use]
    pub fn schema_location(schema_id: &str) -> Self {
        Self::root().below(&["schemas", schema_id])
    }

    /// The location of the enum `enum_id`: `/enums/<enum id>`.
    #[must_use]
    pub fn enum_location(enum_id: &str) -> Self {
        Self::root().below(&["enums", enum_id])
    }

    /// The location of the paging style `style_id`: `/pagings/<style id>`.
    #[must_use]
    pub fn paging_location(style_id: &str) -> Self {
        Self::root().below(&["pagings", style_id])
    }

    /// The location of the error code `code` in the errors registry: `/errors/<code>`.
    #[must_use]
    pub fn error_location(code: &str) -> Self {
        Self::root().below(&["errors", code])
    }

    /// The location of the operation at `operation_index` of the IR's `operations`.
    #[must_use]
    pub fn operation_location(operation_index: usize, operation_id: OperationId) -> Self {
        Self {
            member: format!("/operations/{operation_index}"),
            operation: Some(operation_id),
        }
    }

    /// The location of a member below this one, each segment escaped as a JSON Pointer token
    /// (RFC 6901); an index segment is its decimal text.
    #[must_use]
    pub fn below(&self, segments: &[&str]) -> Self {
        let tokens: Vec<String> = segments
            .iter()
            .map(|segment| escape_pointer(segment))
            .collect();

        Self {
            member: format!("{}/{}", self.member, tokens.join("/")),
            operation: self.operation.clone(),
        }
    }

    /// The location of the item at `index` of the list `key` below this one: `<this>/<key>/<index>`.
    #[must_use]
    pub fn below_index(&self, key: &str, index: usize) -> Self {
        self.below(&[key, &index.to_string()])
    }

    /// The location of the item at `index` when this location is a list: `<this>/<index>`.
    #[must_use]
    pub fn at_index(&self, index: usize) -> Self {
        self.below(&[&index.to_string()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_location_below_escapes_each_segment_and_keeps_the_operation() {
        let operation = IrLocation::operation_location(3, OperationId::from_static("getUser"));

        let below = operation.below(&["responses", "a/b~c", "0"]);

        assert_eq!(below.member, "/operations/3/responses/a~1b~0c/0");
        assert_eq!(below.operation, Some(OperationId::from_static("getUser")));
        assert_eq!(IrLocation::schema_location("User").member, "/schemas/User");
    }

    #[test]
    fn no_segment_below_adds_a_trailing_slash_as_the_typescript_does() {
        let schema = IrLocation::schema_location("User");

        assert_eq!(schema.below(&[]).member, "/schemas/User/");
    }

    #[test]
    fn an_index_below_is_its_decimal_text() {
        let operation = IrLocation::operation_location(3, OperationId::from_static("getUser"));

        assert_eq!(
            operation.below_index("responses", 12).member,
            "/operations/3/responses/12"
        );
        assert_eq!(
            operation.below(&["params", "query"]).at_index(0).member,
            "/operations/3/params/query/0"
        );
        assert_eq!(
            operation.below_index("responses", 1).operation,
            Some(OperationId::from_static("getUser"))
        );
    }

    #[test]
    fn a_registry_root_escapes_its_id() {
        assert_eq!(IrLocation::enum_location("a/b").member, "/enums/a~1b");
        assert_eq!(
            IrLocation::paging_location("cursor").member,
            "/pagings/cursor"
        );
        assert_eq!(
            IrLocation::error_location("api.not_found").member,
            "/errors/api.not_found"
        );
    }
}
