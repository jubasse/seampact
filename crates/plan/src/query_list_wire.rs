//! How a query list goes on the wire.

use seampact_ir::QueryWire;

/// The wire form of a query list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QueryListWire {
    /// The exploded default `repeat` form: `tag=a&tag=b`.
    RepeatedList,
    /// The unexploded `comma` form: `tag=a,b`.
    List,
}

impl QueryListWire {
    /// The form as the TypeScript names it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RepeatedList => "repeatedList",
            Self::List => "list",
        }
    }
}

/// The wire form of a query list sent as `wire` says.
#[must_use]
pub const fn query_list_wire_of(wire: &QueryWire) -> QueryListWire {
    if wire.explode {
        QueryListWire::RepeatedList
    } else {
        QueryListWire::List
    }
}
