//! The readers a generated validation calls: each checks a value and converts it in one step.

use std::ops::{Bound, RangeBounds};

use serde_json::Value;

use crate::body_proofs::BodyProofs;
use crate::input_object::InputObject;
use crate::input_place::Place;
use crate::issue::{Issues, RequestPart};
use crate::request::DecodedRequest;

/// 2^53 - 1: past it a contract's plain integer has no exact value on every server.
pub(crate) const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

pub(crate) const REQUIRED_RULE: &str = "required";
const TYPE_RULE: &str = "type";
const ENUM_RULE: &str = "enum";
const ONE_OF_RULE: &str = "oneOf";
const MINIMUM_RULE: &str = "minimum";
const MAXIMUM_RULE: &str = "maximum";
const MIN_ITEMS_RULE: &str = "minItems";
const MAX_ITEMS_RULE: &str = "maxItems";
const MULTIPLE_OF_RULE: &str = "multipleOf";

/// A value that has no conversion: its issue is in the list, unless the list is full.
///
/// Only the readers of this crate make one, so a validation never fails without an issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid(());

impl Invalid {
    pub(crate) const REPORTED: Self = Self(());
}

/// Runs the conversion of an object whose members are all read.
///
/// A wide struct takes kilobytes of stack to convert. In its own frame, never inlined, they are taken once the nested
/// values are read, not under each of them.
///
/// # Errors
///
/// That of `convert`.
#[inline(never)]
pub fn build_value<T>(convert: impl FnOnce() -> Result<T, Invalid>) -> Result<T, Invalid> {
    convert()
}

/// A value of a request, sent or not, and its place in it.
#[derive(Clone, Copy)]
pub struct InputValue<'walk> {
    sent: Option<&'walk Value>,
    place: Place<'walk>,
    /// The proofs this body carries beside the members of its schema.
    proofs: Option<&'walk BodyProofs<'walk>>,
    /// The member that tells which variant of a union this object is.
    tag: Option<&'walk str>,
}

impl<'walk> InputValue<'walk> {
    /// The body of a request.
    #[must_use]
    pub fn body(request: &'walk DecodedRequest) -> Self {
        Self::at(request.body(), Place::Part(RequestPart::Body))
    }

    pub(crate) const fn at(sent: Option<&'walk Value>, place: Place<'walk>) -> Self {
        Self {
            sent,
            place,
            proofs: None,
            tag: None,
        }
    }

    /// The same body, which also carries `proofs`: the reader of its schema checks them, before it refuses the members
    /// it does not know.
    #[must_use]
    pub const fn with_proofs(mut self, proofs: &'walk BodyProofs<'walk>) -> Self {
        self.proofs = Some(proofs);

        self
    }

    /// The value `read` converts.
    ///
    /// # Errors
    ///
    /// That of `read`, or [`Invalid`] once the list of issues is full.
    pub fn read<T>(
        &self,
        issues: &mut Issues,
        read: impl FnOnce(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>,
    ) -> Result<T, Invalid> {
        if issues.is_full() {
            return Err(Invalid::REPORTED);
        }

        read(self, issues)
    }

    /// Reports that the value breaks a rule of the contract, and that it has no conversion.
    pub fn refuse(&self, rule: &'static str, issues: &mut Issues) -> Invalid {
        issues.push(self.place.issue(rule));

        Invalid::REPORTED
    }

    /// Reports that the value breaks a rule of the contract, unless it `holds`.
    pub fn check(&self, holds: bool, rule: &'static str, issues: &mut Issues) {
        if !holds {
            issues.push(self.place.issue(rule));
        }
    }

    /// The value as the client wrote it, whatever its type but `null`.
    ///
    /// # Errors
    ///
    /// [`Invalid`] when it is `null` or was not sent.
    pub fn json(&self, issues: &mut Issues) -> Result<&'walk Value, Invalid> {
        let value = self.json_or_null(issues)?;

        if value.is_null() {
            return Err(self.refuse(TYPE_RULE, issues));
        }

        Ok(value)
    }

    /// The value as the client wrote it, whatever its type.
    ///
    /// # Errors
    ///
    /// [`Invalid`] when it was not sent.
    pub fn json_or_null(&self, issues: &mut Issues) -> Result<&'walk Value, Invalid> {
        self.sent.ok_or_else(|| self.refuse(REQUIRED_RULE, issues))
    }

    /// The value when it is a text.
    ///
    /// # Errors
    ///
    /// [`Invalid`] when it is not.
    pub fn text(&self, issues: &mut Issues) -> Result<&'walk str, Invalid> {
        self.typed(Value::as_str, issues)
    }

    /// The value when it is `true` or `false`.
    ///
    /// # Errors
    ///
    /// [`Invalid`] when it is not.
    pub fn boolean(&self, issues: &mut Issues) -> Result<bool, Invalid> {
        self.typed(Value::as_bool, issues)
    }

    /// The value when it is a number.
    ///
    /// # Errors
    ///
    /// [`Invalid`] when it is not.
    pub fn number(&self, issues: &mut Issues) -> Result<f64, Invalid> {
        self.typed(Value::as_f64, issues)
    }

    /// The value when it is a whole number, however it is written: `1.0` is 1.
    ///
    /// One past 2^53 - 1, on either side of zero, breaks `maximum` or `minimum`; it is then the nearest number that
    /// does not, so the bounds of the contract are still checked.
    ///
    /// # Errors
    ///
    /// [`Invalid`] when it is not a whole number.
    pub fn integer(&self, issues: &mut Issues) -> Result<i64, Invalid> {
        let double = self.number(issues)?;

        if double.fract() != 0.0 {
            return Err(self.refuse(TYPE_RULE, issues));
        }

        if let Some(integer) = self.safe_integer() {
            return Ok(integer);
        }

        if double < 0.0 {
            self.check(false, MINIMUM_RULE, issues);

            return Ok(-MAX_SAFE_INTEGER);
        }

        self.check(false, MAXIMUM_RULE, issues);

        Ok(MAX_SAFE_INTEGER)
    }

    /// Reports that an integer is no multiple of the step of the contract, unless it `holds`.
    ///
    /// No step is checked past 2^53 - 1: [`Self::integer`] reported the value and gave another number in its place.
    pub fn check_step(&self, holds: bool, issues: &mut Issues) {
        self.check(
            holds || self.safe_integer().is_none(),
            MULTIPLE_OF_RULE,
            issues,
        );
    }

    /// The integer sent, when its magnitude is at most 2^53 - 1.
    fn safe_integer(&self) -> Option<i64> {
        self.sent
            .and_then(Value::as_i64)
            .filter(|integer| integer.unsigned_abs() <= MAX_SAFE_INTEGER.unsigned_abs())
    }

    /// The value of an enum that `read` finds for the text sent.
    ///
    /// # Errors
    ///
    /// [`Invalid`] for an absent value, or when there is none for the one sent: the rule is then `enum`.
    pub fn one_of<T>(
        &self,
        issues: &mut Issues,
        read: impl FnOnce(&str) -> Option<T>,
    ) -> Result<T, Invalid> {
        self.json_or_null(issues)?
            .as_str()
            .and_then(read)
            .ok_or_else(|| self.refuse(ENUM_RULE, issues))
    }

    /// The text of the member `name`, which tells the variant of a union.
    ///
    /// # Errors
    ///
    /// [`Invalid`] when the value is no object, or as [`Self::refuse_tag`] when the member is no text.
    pub fn tag(&self, name: &str, issues: &mut Issues) -> Result<&'walk str, Invalid> {
        self.typed(Value::as_object, issues)?
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| self.refuse_tag(name, issues))
    }

    /// Reports that the member `name` tells no variant of the union.
    pub fn refuse_tag(&self, name: &str, issues: &mut Issues) -> Invalid {
        issues.push(
            Place::Member {
                parent: &self.place,
                name,
            }
            .issue(ONE_OF_RULE),
        );

        Invalid::REPORTED
    }

    /// The same value for the readers of its variant, which do not declare the member `name`.
    #[must_use]
    pub const fn tagged_by(mut self, name: &'walk str) -> Self {
        self.tag = Some(name);

        self
    }

    /// What `wrap` makes of the value `read` converts, in a frame of its own.
    ///
    /// Each arm of a union reads its variant through it: inlined, the temporaries of every variant would take stack
    /// under each nested value.
    ///
    /// # Errors
    ///
    /// That of `read`.
    #[inline(never)]
    pub fn read_apart<T, Wrapped>(
        &self,
        issues: &mut Issues,
        read: impl FnOnce(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>,
        wrap: impl FnOnce(T) -> Wrapped,
    ) -> Result<Wrapped, Invalid> {
        read(self, issues).map(wrap)
    }

    /// The value `read` converts; none when it is `null`.
    ///
    /// # Errors
    ///
    /// That of `read`.
    pub fn nullable<T>(
        &self,
        issues: &mut Issues,
        read: impl FnOnce(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>,
    ) -> Result<Option<T>, Invalid> {
        if self.is_null() {
            return Ok(None);
        }

        read(self, issues).map(Some)
    }

    /// The items `read` converts, when the value is a list that holds as many as `count`.
    ///
    /// The items of a list that is too long are not read: one request could hold a great many.
    ///
    /// # Errors
    ///
    /// [`Invalid`] when it is not a list, holds too many items, or one of them has no conversion.
    pub fn list<T>(
        &self,
        count: impl RangeBounds<usize>,
        issues: &mut Issues,
        mut read: impl FnMut(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>,
    ) -> Result<Vec<T>, Invalid> {
        let items = self.typed(Value::as_array, issues)?;
        let is_too_long = match count.end_bound() {
            Bound::Included(most) => items.len() > *most,
            Bound::Excluded(end) => items.len() >= *end,
            Bound::Unbounded => false,
        };

        if is_too_long {
            return Err(self.refuse(MAX_ITEMS_RULE, issues));
        }

        let mut converted = Ok(Vec::with_capacity(items.len()));

        for (index, item) in items.iter().enumerate() {
            if issues.is_full() {
                return Err(Invalid::REPORTED);
            }

            let place = Place::Item {
                parent: &self.place,
                index,
            };

            match (
                read(&InputValue::at(Some(item), place), issues),
                &mut converted,
            ) {
                (Ok(value), Ok(values)) => values.push(value),
                (Ok(_), Err(_)) => {}
                (Err(invalid), _) => converted = Err(invalid),
            }
        }

        self.check(count.contains(&items.len()), MIN_ITEMS_RULE, issues);

        converted
    }

    /// The members of the value, when it is an object.
    ///
    /// # Errors
    ///
    /// [`Invalid`] when it is not.
    pub fn object(&self, issues: &mut Issues) -> Result<InputObject<'walk>, Invalid> {
        let members = self.typed(Value::as_object, issues)?;

        Ok(InputObject::new(members, self.place)
            .with_proofs(self.proofs)
            .with_tag(self.tag))
    }

    pub(crate) const fn is_sent(&self) -> bool {
        self.sent.is_some()
    }

    pub(crate) fn is_null(&self) -> bool {
        self.sent.is_some_and(Value::is_null)
    }

    fn typed<T>(
        &self,
        convert: impl FnOnce(&'walk Value) -> Option<T>,
        issues: &mut Issues,
    ) -> Result<T, Invalid> {
        let value = self.json_or_null(issues)?;

        convert(value).ok_or_else(|| self.refuse(TYPE_RULE, issues))
    }
}
