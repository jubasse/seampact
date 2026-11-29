//! A generated JSON file: a value serialized as compact JSON, laid out by the writer.

use std::fmt;

use seampact_diagnostics::InternalError;
use seampact_json::{JsonValue, stringify_json};
use serde::ser::{self, Serialize};

use crate::{GeneratedFile, TargetFailure};

impl GeneratedFile {
    /// The file at `path` holding `value` as compact JSON in its own member order, as
    /// `JSON.stringify(value)` writes it; the writer lays it out with `indented_json`.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a value JSON cannot hold: a non-finite number, a map key
    /// that is not a string, or a failing `Serialize` implementation.
    pub fn json(path: impl Into<String>, value: &impl Serialize) -> Result<Self, TargetFailure> {
        let path = path.into();
        let not_serializable = |reason: String| {
            TargetFailure::Internal(InternalError::new(format!(
                "the generated file {path} holds a value JSON cannot write: {reason}"
            )))
        };

        value
            .serialize(FiniteNumberCheck)
            .map_err(|error| not_serializable(error.0))?;

        let serde_value =
            serde_json::to_value(value).map_err(|error| not_serializable(error.to_string()))?;
        let json_value = JsonValue::try_from(serde_value)
            .map_err(|error| not_serializable(error.to_string()))?;
        let contents = stringify_json(&json_value);

        Ok(Self { path, contents })
    }
}

/// Why a value has no JSON text.
#[derive(Debug)]
struct NotSerializable(String);

impl fmt::Display for NotSerializable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for NotSerializable {}

impl ser::Error for NotSerializable {
    fn custom<Message: fmt::Display>(message: Message) -> Self {
        Self(message.to_string())
    }
}

/// A serializer that writes nothing and fails on a non-finite number, which `serde_json` would
/// write as `null`.
#[derive(Debug, Clone, Copy)]
struct FiniteNumberCheck;

type Checked = Result<(), NotSerializable>;

fn finite(number: f64) -> Checked {
    if number.is_finite() {
        Ok(())
    } else {
        Err(NotSerializable(format!(
            "the number {number} is not finite"
        )))
    }
}

impl ser::Serializer for FiniteNumberCheck {
    type Ok = ();
    type Error = NotSerializable;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_bool(self, _value: bool) -> Checked {
        Ok(())
    }

    fn serialize_i64(self, _value: i64) -> Checked {
        Ok(())
    }

    fn serialize_i128(self, _value: i128) -> Checked {
        Ok(())
    }

    fn serialize_u64(self, _value: u64) -> Checked {
        Ok(())
    }

    fn serialize_u128(self, _value: u128) -> Checked {
        Ok(())
    }

    fn serialize_i8(self, _value: i8) -> Checked {
        Ok(())
    }

    fn serialize_i16(self, _value: i16) -> Checked {
        Ok(())
    }

    fn serialize_i32(self, _value: i32) -> Checked {
        Ok(())
    }

    fn serialize_u8(self, _value: u8) -> Checked {
        Ok(())
    }

    fn serialize_u16(self, _value: u16) -> Checked {
        Ok(())
    }

    fn serialize_u32(self, _value: u32) -> Checked {
        Ok(())
    }

    fn serialize_f32(self, value: f32) -> Checked {
        finite(f64::from(value))
    }

    fn serialize_f64(self, value: f64) -> Checked {
        finite(value)
    }

    fn serialize_char(self, _value: char) -> Checked {
        Ok(())
    }

    fn serialize_str(self, _value: &str) -> Checked {
        Ok(())
    }

    fn serialize_bytes(self, _value: &[u8]) -> Checked {
        Ok(())
    }

    fn serialize_none(self) -> Checked {
        Ok(())
    }

    fn serialize_some<Value: ?Sized + Serialize>(self, value: &Value) -> Checked {
        value.serialize(self)
    }

    fn serialize_unit(self) -> Checked {
        Ok(())
    }

    fn serialize_unit_struct(self, _name: &'static str) -> Checked {
        Ok(())
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
    ) -> Checked {
        Ok(())
    }

    fn serialize_newtype_struct<Value: ?Sized + Serialize>(
        self,
        _name: &'static str,
        value: &Value,
    ) -> Checked {
        value.serialize(self)
    }

    fn serialize_newtype_variant<Value: ?Sized + Serialize>(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        value: &Value,
    ) -> Checked {
        value.serialize(self)
    }

    fn serialize_seq(self, _length: Option<usize>) -> Result<Self, NotSerializable> {
        Ok(self)
    }

    fn serialize_tuple(self, _length: usize) -> Result<Self, NotSerializable> {
        Ok(self)
    }

    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _length: usize,
    ) -> Result<Self, NotSerializable> {
        Ok(self)
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _length: usize,
    ) -> Result<Self, NotSerializable> {
        Ok(self)
    }

    fn serialize_map(self, _length: Option<usize>) -> Result<Self, NotSerializable> {
        Ok(self)
    }

    fn serialize_struct(
        self,
        _name: &'static str,
        _length: usize,
    ) -> Result<Self, NotSerializable> {
        Ok(self)
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        _variant: &'static str,
        _length: usize,
    ) -> Result<Self, NotSerializable> {
        Ok(self)
    }
}

impl ser::SerializeSeq for FiniteNumberCheck {
    type Ok = ();
    type Error = NotSerializable;

    fn serialize_element<Value: ?Sized + Serialize>(&mut self, value: &Value) -> Checked {
        value.serialize(*self)
    }

    fn end(self) -> Checked {
        Ok(())
    }
}

impl ser::SerializeTuple for FiniteNumberCheck {
    type Ok = ();
    type Error = NotSerializable;

    fn serialize_element<Value: ?Sized + Serialize>(&mut self, value: &Value) -> Checked {
        value.serialize(*self)
    }

    fn end(self) -> Checked {
        Ok(())
    }
}

impl ser::SerializeTupleStruct for FiniteNumberCheck {
    type Ok = ();
    type Error = NotSerializable;

    fn serialize_field<Value: ?Sized + Serialize>(&mut self, value: &Value) -> Checked {
        value.serialize(*self)
    }

    fn end(self) -> Checked {
        Ok(())
    }
}

impl ser::SerializeTupleVariant for FiniteNumberCheck {
    type Ok = ();
    type Error = NotSerializable;

    fn serialize_field<Value: ?Sized + Serialize>(&mut self, value: &Value) -> Checked {
        value.serialize(*self)
    }

    fn end(self) -> Checked {
        Ok(())
    }
}

impl ser::SerializeMap for FiniteNumberCheck {
    type Ok = ();
    type Error = NotSerializable;

    fn serialize_key<Key: ?Sized + Serialize>(&mut self, key: &Key) -> Checked {
        key.serialize(*self)
    }

    fn serialize_value<Value: ?Sized + Serialize>(&mut self, value: &Value) -> Checked {
        value.serialize(*self)
    }

    fn end(self) -> Checked {
        Ok(())
    }
}

impl ser::SerializeStruct for FiniteNumberCheck {
    type Ok = ();
    type Error = NotSerializable;

    fn serialize_field<Value: ?Sized + Serialize>(
        &mut self,
        _key: &'static str,
        value: &Value,
    ) -> Checked {
        value.serialize(*self)
    }

    fn end(self) -> Checked {
        Ok(())
    }
}

impl ser::SerializeStructVariant for FiniteNumberCheck {
    type Ok = ();
    type Error = NotSerializable;

    fn serialize_field<Value: ?Sized + Serialize>(
        &mut self,
        _key: &'static str,
        value: &Value,
    ) -> Checked {
        value.serialize(*self)
    }

    fn end(self) -> Checked {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde::Serialize;

    use super::*;

    #[derive(Serialize)]
    struct Manifest {
        name: &'static str,
        version: u32,
        ratio: f64,
        tags: Vec<&'static str>,
    }

    fn internal_message(failure: TargetFailure) -> String {
        match failure {
            TargetFailure::Internal(error) => error.to_string(),
            TargetFailure::Refused(refused) => panic!("expected an internal error, got {refused}"),
        }
    }

    #[test]
    fn writes_compact_json_in_member_order() {
        let manifest = Manifest {
            name: "tasks \"api\"",
            version: 2,
            ratio: 0.5,
            tags: vec!["b", "a"],
        };
        let file = GeneratedFile::json("manifest.json", &manifest);

        assert_eq!(
            file,
            Ok(GeneratedFile {
                path: "manifest.json".to_owned(),
                contents: r#"{"name":"tasks \"api\"","version":2,"ratio":0.5,"tags":["b","a"]}"#
                    .to_owned(),
            })
        );
    }

    #[test]
    fn writes_integral_floats_as_javascript_does() {
        let file = GeneratedFile::json("numbers.json", &[1.0, -0.0, 1e21]);

        assert_eq!(file.map(|file| file.contents), Ok("[1,0,1e+21]".to_owned()));
    }

    #[test]
    fn refuses_a_non_finite_number_as_an_internal_error() {
        for number in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let failure = GeneratedFile::json("numbers.json", &vec![Some(number)]);

            let message = failure.map_err(internal_message).err().unwrap_or_default();

            assert!(message.contains("numbers.json"), "{message}");
            assert!(message.contains("is not finite"), "{message}");
        }
    }

    #[test]
    fn refuses_a_key_that_is_not_a_string_as_an_internal_error() {
        let by_pair: BTreeMap<(u8, u8), &str> = BTreeMap::from([((1, 2), "pair")]);

        let message = GeneratedFile::json("keys.json", &by_pair)
            .map_err(internal_message)
            .err()
            .unwrap_or_default();

        assert!(message.contains("keys.json"), "{message}");
        assert!(message.contains("key must be a string"), "{message}");
    }
}
