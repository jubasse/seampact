//! A member that a contract declares both optional and nullable.

use serde::{Deserialize, Deserializer, Serialize, Serializer, ser};

/// A member that may be absent, `null` or a value: three different things in a partial update.
///
/// Generated structs skip an absent member when they are written, and read a missing one as [`Field::Absent`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Field<T> {
    /// The object has no such member.
    #[default]
    Absent,
    /// The member is `null`.
    Null,
    /// The member has a value.
    Value(T),
}

impl<T> Field<T> {
    /// Whether the object has no such member.
    #[must_use]
    pub const fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }
}

impl<T: Serialize> Serialize for Field<T> {
    /// An absent member has no JSON of its own: `skip_serializing_if = "Field::is_absent"` leaves it out.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Absent => Err(ser::Error::custom(
                "an absent member has no JSON value: skip it with `skip_serializing_if = \"Field::is_absent\"`",
            )),
            Self::Null => serializer.serialize_none(),
            Self::Value(value) => value.serialize(serializer),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Field<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Option::deserialize(deserializer)?;

        Ok(value.map_or(Self::Null, Self::Value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_and_a_value_are_read_and_written_as_they_are() {
        for (text, field) in [("null", Field::Null), ("7", Field::Value(7))] {
            let read: Field<i64> = serde_json::from_str(text).unwrap();

            assert_eq!(read, field, "read {text}");
            assert_eq!(serde_json::to_string(&field).unwrap(), text);
        }
    }

    #[test]
    fn an_absent_member_is_never_written_as_null() {
        let refusal = serde_json::to_string(&Field::<i64>::default()).unwrap_err();

        assert!(refusal.to_string().contains("skip_serializing_if"));
    }
}
