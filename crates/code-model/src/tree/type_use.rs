//! A type as a declaration, a member or a parameter writes it.

use crate::tree::Attribute;

use crate::tree::Expression;

/// A written type: a name with its type arguments, or a nullable type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeUse {
    /// A type name as written in the file (`string`, `Task`, `list`, `List`), with its type
    /// arguments; a language without generics prints the name alone.
    Named {
        /// The written name.
        name: String,
        /// The type arguments, empty for none.
        arguments: Vec<TypeUse>,
    },
    /// A type that admits null: `?T` in PHP, `T | None` in Python, `T` in Java.
    Nullable(Box<TypeUse>),
    /// A type with annotations written before it: `@NotNull String` in Java.
    Annotated {
        /// The annotations, in the order written.
        attributes: Vec<Attribute>,
        /// The annotated type.
        inner: Box<TypeUse>,
    },
    /// A type with metadata, `typing.Annotated[base, metadata...]` in Python: a language
    /// without it prints the base alone.
    WithMetadata {
        /// The written name of the annotation type, such as `_typing.Annotated`.
        name: String,
        /// The annotated type.
        base: Box<TypeUse>,
        /// The metadata, each written as an expression.
        metadata: Vec<Expression>,
    },
}

impl TypeUse {
    /// The type named `name`, with no type argument.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self::Named {
            name: name.to_owned(),
            arguments: Vec::new(),
        }
    }

    /// This type with `attributes` written before it.
    #[must_use]
    pub fn annotated(self, attributes: Vec<Attribute>) -> Self {
        if attributes.is_empty() {
            return self;
        }

        if let Self::Annotated {
            attributes: mut written,
            inner,
        } = self
        {
            written.extend(attributes);

            return Self::Annotated {
                attributes: written,
                inner,
            };
        }

        Self::Annotated {
            attributes,
            inner: Box::new(self),
        }
    }

    /// This type, admitting null.
    #[must_use]
    pub fn nullable(self) -> Self {
        Self::Nullable(Box::new(self))
    }
}
