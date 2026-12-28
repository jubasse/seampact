//! The members of an object of a request, read by name.

use serde_json::{Map, Value};

use crate::body_proofs::BodyProofs;
use crate::field::Field;
use crate::input_place::Place;
use crate::input_value::{InputValue, Invalid};
use crate::issue::{Issues, RequestPart};
use crate::request::DecodedRequest;

const UNKNOWN_KEYS_RULE: &str = "unknownKeys";
const EXCLUSIVE_CURSORS_RULE: &str = "exclusiveCursors";

/// An object of a request: a part of it that has names, or a value of its body.
///
/// Its members are read in the order of the contract, then the unknown ones are refused: a reply lists the issues in
/// the order they are found.
#[derive(Clone, Copy)]
pub struct InputObject<'walk> {
    members: &'walk Map<String, Value>,
    place: Place<'walk>,
    proofs: Option<&'walk BodyProofs<'walk>>,
    tag: Option<&'walk str>,
}

impl<'walk> InputObject<'walk> {
    pub(crate) const fn new(members: &'walk Map<String, Value>, place: Place<'walk>) -> Self {
        Self {
            members,
            place,
            proofs: None,
            tag: None,
        }
    }

    pub(crate) const fn with_tag(mut self, tag: Option<&'walk str>) -> Self {
        self.tag = tag;

        self
    }

    pub(crate) const fn with_proofs(mut self, proofs: Option<&'walk BodyProofs<'walk>>) -> Self {
        self.proofs = proofs;

        self
    }

    /// The path parameters of a request.
    #[must_use]
    pub fn path(request: &'walk DecodedRequest) -> Self {
        Self::new(request.path(), Place::Part(RequestPart::Path))
    }

    /// The query parameters of a request, undeclared ones included.
    #[must_use]
    pub fn query(request: &'walk DecodedRequest) -> Self {
        Self::new(request.query(), Place::Part(RequestPart::Query))
    }

    /// The declared headers of a request, by lower-case name.
    #[must_use]
    pub fn headers(request: &'walk DecodedRequest) -> Self {
        Self::new(request.headers(), Place::Part(RequestPart::Headers))
    }

    /// The value `read` converts for a member, sent or not: the readers of [`InputValue`] refuse an absent value.
    ///
    /// # Errors
    ///
    /// That of `read`, or [`Invalid`] once the list of issues is full.
    pub fn required<T>(
        &self,
        name: &str,
        issues: &mut Issues,
        read: impl FnOnce(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>,
    ) -> Result<T, Invalid> {
        if issues.is_full() {
            return Err(Invalid::REPORTED);
        }

        read(&self.member(name), issues)
    }

    /// The value `read` converts for a member; none when it was not sent.
    ///
    /// # Errors
    ///
    /// That of `read`, or [`Invalid`] once the list of issues is full.
    pub fn optional<T>(
        &self,
        name: &str,
        issues: &mut Issues,
        read: impl FnOnce(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>,
    ) -> Result<Option<T>, Invalid> {
        if !self.member(name).is_sent() {
            return Ok(None);
        }

        self.required(name, issues, read).map(Some)
    }

    /// The value `read` converts for a member that may be absent, `null` or a value.
    ///
    /// # Errors
    ///
    /// That of `read`, or [`Invalid`] once the list of issues is full.
    pub fn optional_nullable<T>(
        &self,
        name: &str,
        issues: &mut Issues,
        read: impl FnOnce(&InputValue<'_>, &mut Issues) -> Result<T, Invalid>,
    ) -> Result<Field<T>, Invalid> {
        let member = self.member(name);

        if !member.is_sent() {
            return Ok(Field::Absent);
        }

        if member.is_null() {
            return Ok(Field::Null);
        }

        self.required(name, issues, read).map(Field::Value)
    }

    /// Reports each member the contract does not declare, `names` being those it does.
    ///
    /// The proofs of the body are checked first, and are known: their issues come after those of the members, before
    /// the unknown ones.
    pub fn refuse_unknown_members(&self, names: &[&str], issues: &mut Issues) {
        let proof_names = self.proofs.map_or(&[][..], |proofs| proofs.names);

        if let Some(proofs) = self.proofs {
            (proofs.check)(self, issues);
        }

        for name in self.members.keys() {
            if issues.is_full() {
                return;
            }

            let is_known = names.contains(&name.as_str())
                || proof_names.contains(&name.as_str())
                || self.tag == Some(name);

            self.member(name).check(is_known, UNKNOWN_KEYS_RULE, issues);
        }
    }

    /// Reports the member `before` when `after` was sent too: a page starts from one cursor.
    pub fn refuse_both_cursors(&self, after: &str, before: &str, issues: &mut Issues) {
        let are_both_sent = self.member(after).is_sent() && self.member(before).is_sent();

        self.member(before)
            .check(!are_both_sent, EXCLUSIVE_CURSORS_RULE, issues);
    }

    fn member<'object>(&'object self, name: &'object str) -> InputValue<'object> {
        InputValue::at(
            self.members.get(name),
            Place::Member {
                parent: &self.place,
                name,
            },
        )
    }
}
