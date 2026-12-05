//! A language's mapping of the IR's type uses to written types.

/// The written type of each IR type a language maps; its rows come with the language's brief
/// (`PhpTypes.php`, `python_types.py`, `JavaTypes.kt`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TypeMapping {
    /// The type of a `string` scalar.
    pub string: &'static str,
    /// The type of an `integer` scalar.
    pub integer: &'static str,
    /// The type of a `number` scalar.
    pub number: &'static str,
    /// The type of a `boolean` scalar.
    pub boolean: &'static str,
    /// The type of each string `format` the language maps, such as `date-time`.
    pub formats: &'static [(&'static str, &'static str)],
    /// The type of an array, its item type as the type argument.
    pub list: &'static str,
    /// The type of a map, its key and value types as the type arguments.
    pub map: &'static str,
}
