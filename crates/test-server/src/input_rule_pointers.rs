//! Where the `input-rules` case's app rules point, which depends on the consumer's rule library.

use seampact_json::JsonValue;

/// Where the cross-member and unnamed rules point; the body root by default.
///
/// A library without a rule on a whole object points each at the member that carries it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InputRulePointers {
    /// The JSON pointer of the cross-member rule's issue.
    pub cross_member: String,
    /// The JSON pointer of the unnamed rule's issue.
    pub unnamed: String,
}

impl InputRulePointers {
    /// The variables the case's placeholders answer.
    pub(crate) fn variables(&self) -> [(String, JsonValue); 2] {
        [
            ("inputRulesCrossMemberPointer", &self.cross_member),
            ("inputRulesUnnamedPointer", &self.unnamed),
        ]
        .map(|(name, pointer)| (name.to_owned(), JsonValue::text(pointer)))
    }
}
