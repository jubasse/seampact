//! The two directions a schema is read in.

/// A direction of a schema a target knows: `input` for what a server reads, `output` for what it
/// writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SchemaDirection {
    /// What a server reads.
    Input,
    /// What a server writes.
    Output,
}

impl SchemaDirection {
    /// The direction as the IR writes it in a schema's `directions`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Output => "output",
        }
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::Direction;

    use super::*;

    #[test]
    fn writes_each_direction_as_the_ir_does() {
        let pairs = [
            (SchemaDirection::Input, Direction::Input),
            (SchemaDirection::Output, Direction::Output),
        ];

        for (schema_direction, ir_direction) in pairs {
            assert_eq!(schema_direction.as_str(), ir_direction.as_str());
        }
    }
}
