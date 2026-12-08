//! The response header semantics that carry the deprecation of an operation.

use seampact_ir::ResponseHeaderSemantic;

/// The headers that carry the deprecation of an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeprecationSemantic {
    Deprecation,
    Sunset,
    SuccessorLink,
}

impl DeprecationSemantic {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Deprecation => "deprecation",
            Self::Sunset => "sunset",
            Self::SuccessorLink => "successorLink",
        }
    }

    pub(crate) fn of(semantic: Option<&ResponseHeaderSemantic>) -> Option<Self> {
        match semantic {
            Some(ResponseHeaderSemantic::Deprecation) => Some(Self::Deprecation),
            Some(ResponseHeaderSemantic::Sunset) => Some(Self::Sunset),
            Some(ResponseHeaderSemantic::SuccessorLink) => Some(Self::SuccessorLink),
            _ => None,
        }
    }
}
