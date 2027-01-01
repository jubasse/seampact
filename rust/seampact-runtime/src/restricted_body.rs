//! The JSON of a reply some of whose members only some callers may see.

use std::fmt;

use serde::{Serialize, Serializer};
use serde_json::Value;

use crate::failure::{Failure, FailureCause};
use crate::hook_result::Decision;

/// The segment of a field pointer that stands for each item of a list or each value of a map.
const EACH_VALUE: &str = "*";

/// The JSON of the handler's body, from which the boundary removes each member the caller has no right to.
///
/// The app's own value is never changed. `Debug` shows nothing of it.
pub struct RestrictedBody {
    root: BodyRoot,
    value: Value,
}

/// Where the schema the rights name starts in a body. A list of its values is entered in each case.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BodyRoot {
    Schema(&'static str),
    TableOf(&'static str),
    Unrestricted,
}

/// An object of a [`RestrictedBody`] that has a restricted member, so that the right has to be decided.
#[derive(Clone, PartialEq, Eq)]
pub struct RestrictedHolder {
    /// The JSON Pointer of the object, each item by its index and each value of a map by its key.
    at: String,
    member: String,
}

impl RestrictedBody {
    /// The JSON of `payload`, a value of `schema` or a list of them.
    ///
    /// # Errors
    ///
    /// The unexpected failure of a payload that is not JSON.
    pub fn new(schema: &'static str, payload: &impl Serialize) -> Result<Self, Failure> {
        Self::of(BodyRoot::Schema(schema), payload)
    }

    /// The JSON of `payload`, values of `schema` by their key.
    ///
    /// # Errors
    ///
    /// The unexpected failure of a payload that is not JSON.
    pub fn table(schema: &'static str, payload: &impl Serialize) -> Result<Self, Failure> {
        Self::of(BodyRoot::TableOf(schema), payload)
    }

    /// The JSON of `payload`, the body of a status no right of the operation restricts.
    ///
    /// # Errors
    ///
    /// The unexpected failure of a payload that is not JSON.
    pub fn unrestricted(payload: &impl Serialize) -> Result<Self, Failure> {
        Self::of(BodyRoot::Unrestricted, payload)
    }

    fn of(root: BodyRoot, payload: &impl Serialize) -> Result<Self, Failure> {
        let value = serde_json::to_value(payload).map_err(Failure::unexpected)?;

        Ok(Self { root, value })
    }

    /// The objects that have the member at the field pointer `pointer` of `schema`, `null` included, in their order.
    ///
    /// None when the body is of another schema. `*` stands for each item of a list or value of a map. The pointer
    /// starts at the schema, so it holds in each item of a list or a table of it.
    #[must_use]
    pub fn holders(&self, schema: &str, pointer: &str) -> Vec<RestrictedHolder> {
        let segments: Vec<String> = pointer.split('/').skip(1).map(unescaped).collect();
        let mut holders = Vec::new();

        match (self.root, &self.value) {
            (BodyRoot::Schema(id), body) if id == schema => {
                add_root_holders(&mut holders, body, &segments, String::new());
            }
            (BodyRoot::TableOf(id), Value::Object(entries)) if id == schema => {
                for (key, entry) in entries {
                    let at = format!("/{}", escaped(key));

                    add_root_holders(&mut holders, entry, &segments, at);
                }
            }
            _ => {}
        }

        holders
    }

    /// The text member `name` of `holder`, the id its right is asked of; none when it has no such text.
    #[must_use]
    pub fn subject(&self, holder: &RestrictedHolder, name: &str) -> Option<&str> {
        self.value.pointer(&holder.at)?.get(name)?.as_str()
    }

    /// Keeps the member of `holder` when the app's hook allows it, and removes it when the hook denies it.
    ///
    /// # Errors
    ///
    /// The unexpected failure of the hook: nothing of the body may go out.
    pub fn settle<Denial: Into<Failure>>(
        &mut self,
        holder: &RestrictedHolder,
        decision: Decision<Denial>,
    ) -> Result<(), Failure> {
        let Err(denial) = decision.into_result() else {
            return Ok(());
        };

        if matches!(denial.cause, FailureCause::Unexpected(_)) {
            return Err(denial);
        }

        self.hide(holder);

        Ok(())
    }

    /// Removes the member of `holder`, whose right cannot be asked.
    pub fn hide(&mut self, holder: &RestrictedHolder) {
        if let Some(Value::Object(members)) = self.value.pointer_mut(&holder.at) {
            members.remove(&holder.member);
        }
    }
}

impl Serialize for RestrictedBody {
    fn serialize<Target: Serializer>(&self, target: Target) -> Result<Target::Ok, Target::Error> {
        self.value.serialize(target)
    }
}

impl fmt::Debug for RestrictedBody {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RestrictedBody")
            .finish_non_exhaustive()
    }
}

/// The key of a map may be the app's data.
impl fmt::Debug for RestrictedHolder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RestrictedHolder")
            .field("member", &self.member)
            .finish_non_exhaustive()
    }
}

/// Adds the holders of each value of the schema in `value`, a list of them or one. No segment stands for such a list.
fn add_root_holders(
    holders: &mut Vec<RestrictedHolder>,
    value: &Value,
    segments: &[String],
    at: String,
) {
    let Value::Array(items) = value else {
        add_holders(holders, value, segments, at);

        return;
    };

    for (index, item) in items.iter().enumerate() {
        add_root_holders(holders, item, segments, format!("{at}/{index}"));
    }
}

/// Adds the objects of `value`, which is at the pointer `at`, that have the member `segments` lead to.
fn add_holders(
    holders: &mut Vec<RestrictedHolder>,
    value: &Value,
    segments: &[String],
    at: String,
) {
    let Some((segment, rest)) = segments.split_first() else {
        return;
    };

    match value {
        Value::Array(items) => {
            let item_segments = if segment == EACH_VALUE {
                rest
            } else {
                segments
            };

            for (index, item) in items.iter().enumerate() {
                add_holders(holders, item, item_segments, format!("{at}/{index}"));
            }
        }
        // The last segment is always the name of a member, even one named `*`.
        Value::Object(members) if segment == EACH_VALUE && !rest.is_empty() => {
            for (key, held) in members {
                add_holders(holders, held, rest, format!("{at}/{}", escaped(key)));
            }
        }
        Value::Object(members) => {
            let Some(held) = members.get(segment) else {
                return;
            };

            if rest.is_empty() {
                holders.push(RestrictedHolder {
                    at,
                    member: segment.clone(),
                });
            } else {
                add_holders(holders, held, rest, format!("{at}/{}", escaped(segment)));
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

fn unescaped(segment: &str) -> String {
    segment.replace("~1", "/").replace("~0", "~")
}

fn escaped(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}
