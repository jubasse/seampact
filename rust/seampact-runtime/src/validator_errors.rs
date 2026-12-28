//! The errors of the `validator` crate, as violations of the app's input rules.

use std::borrow::Cow;

use validator::{ValidationErrors, ValidationErrorsKind};

use crate::input_names::{InputNames, WireShape};
use crate::issue::{MAX_REPORTED_ISSUES, RequestPart, pointer_token};
use crate::violation::Violation;

/// The key under which `validator` keeps the errors of a collection's items inside another collection.
const COLLECTION_KEY: &str = "_tmp_validator";

/// The violations of an input rule written with the `validator` crate (0.21).
///
/// The app derives `Validate` on a struct of its own, which has the fields of the generated input that its rules read,
/// under their generated names: `path`, `query`, `headers` or `body`, then the fields of that part. `names` is the
/// operation's table in the generated `rules.rs`, and the rule's name is the `code` of the error.
///
/// A field the table does not know points at its nearest known parent, as do the entries of a map, whose keys
/// `validator` does not give. A rule on the whole input points at the body, or at the first part when there is none.
///
/// The violations come in the order of the contract. It stops at the hundred a reply reports.
///
/// ```
/// use seampact_runtime::{
///     InputNames, RequestPart, Violation, WireFields, WireMember, WireShape, violations_from,
/// };
/// use validator::Validate;
///
/// #[derive(Validate)]
/// struct CreateTaskRules<'input> {
///     #[validate(nested)]
///     body: BodyRules<'input>,
/// }
///
/// #[derive(Validate)]
/// struct BodyRules<'input> {
///     #[validate(email(code = "ownerEmail"))]
///     owner_email: &'input str,
/// }
///
/// // Generated in `rules.rs`.
/// static CREATE_TASK_NAMES: InputNames = InputNames::new(&[(
///     RequestPart::Body,
///     WireShape::Object(&CREATE_TASK_SCHEMA),
/// )]);
/// static CREATE_TASK_SCHEMA: WireFields =
///     WireFields::new(&[WireMember::new("owner_email", "ownerEmail", WireShape::Value)]);
///
/// let rules = CreateTaskRules { body: BodyRules { owner_email: "nobody" } };
/// let violations = rules.validate().map_or_else(|errors| violations_from(&errors, &CREATE_TASK_NAMES), |()| Vec::new());
///
/// assert_eq!(violations, [Violation::new(RequestPart::Body, "/ownerEmail", "ownerEmail")]);
/// ```
#[must_use]
pub fn violations_from(errors: &ValidationErrors, names: &InputNames) -> Vec<Violation> {
    let mut found = Violations::default();

    for (part, shape) in names.parts {
        if let Some(kind) = errors.errors().get(part_field(*part)) {
            found.add_kind(kind, &Place::root(*part, *shape));
        }
    }

    let is_part = |field: &str| {
        names
            .parts
            .iter()
            .any(|(part, _)| part_field(*part) == field)
    };

    found.add_others(
        errors,
        &Place::root(whole_input(names), WireShape::Value),
        is_part,
    );

    found.violations
}

/// The field of the generated input that holds a part.
const fn part_field(part: RequestPart) -> &'static str {
    match part {
        RequestPart::Path => "path",
        RequestPart::Query => "query",
        RequestPart::Headers => "headers",
        RequestPart::Body => "body",
    }
}

/// The part a rule on the whole input points at.
fn whole_input(names: &InputNames) -> RequestPart {
    let mut parts = names.parts.iter().map(|(part, _)| *part);
    let first_part = parts.next();
    let has_body =
        first_part == Some(RequestPart::Body) || parts.any(|part| part == RequestPart::Body);

    match first_part {
        Some(part) if !has_body => part,
        _ => RequestPart::Body,
    }
}

/// A value of the request, and what is known of its fields.
struct Place {
    part: RequestPart,
    pointer: String,
    shape: WireShape,
}

impl Place {
    const fn root(part: RequestPart, shape: WireShape) -> Self {
        Self {
            part,
            pointer: String::new(),
            shape,
        }
    }

    fn member(&self, name: &str, shape: WireShape) -> Self {
        Self {
            part: self.part,
            pointer: format!("{}/{}", self.pointer, pointer_token(name)),
            shape,
        }
    }

    fn item(&self, index: usize) -> Self {
        match self.shape {
            WireShape::List(item) => self.member(&index.to_string(), *item),
            WireShape::Value | WireShape::Object(_) | WireShape::Map => self.unknown(),
        }
    }

    /// Something inside this value that has no name on the wire: its errors stay here.
    fn unknown(&self) -> Self {
        Self {
            part: self.part,
            pointer: self.pointer.clone(),
            shape: WireShape::Value,
        }
    }
}

#[derive(Default)]
struct Violations {
    violations: Vec<Violation>,
}

impl Violations {
    fn is_full(&self) -> bool {
        self.violations.len() >= MAX_REPORTED_ISSUES
    }

    fn add_kind(&mut self, kind: &ValidationErrorsKind, place: &Place) {
        if self.is_full() {
            return;
        }

        match kind {
            ValidationErrorsKind::Field(errors) => {
                for error in errors
                    .iter()
                    .take(MAX_REPORTED_ISSUES - self.violations.len())
                {
                    self.violations.push(Violation::new(
                        place.part,
                        place.pointer.clone(),
                        error.code.clone(),
                    ));
                }
            }
            ValidationErrorsKind::Struct(errors) => self.add_fields(errors, place),
            ValidationErrorsKind::List(items) => {
                for (index, errors) in items {
                    if self.is_full() {
                        return;
                    }

                    self.add_fields(errors, &place.item(*index));
                }
            }
        }
    }

    fn add_fields(&mut self, errors: &ValidationErrors, place: &Place) {
        let members = match place.shape {
            WireShape::Object(fields) => fields.members,
            WireShape::Value | WireShape::List(_) | WireShape::Map => &[],
        };

        for member in members {
            if let Some(kind) = errors.errors().get(member.field) {
                self.add_kind(kind, &place.member(member.name, member.shape));
            }
        }

        let is_member = |field: &str| members.iter().any(|member| member.field == field);

        self.add_others(errors, place, is_member);
    }

    /// The errors of the fields the table does not know, sorted by name since `validator` keeps no order.
    fn add_others(
        &mut self,
        errors: &ValidationErrors,
        place: &Place,
        is_known: impl Fn(&str) -> bool,
    ) {
        let mut others: Vec<(&Cow<'static, str>, &ValidationErrorsKind)> = errors
            .errors()
            .iter()
            .filter(|(field, _)| !is_known(field))
            .collect();

        others.sort_unstable_by_key(|(field, _)| *field);

        for (field, kind) in others {
            if field == COLLECTION_KEY {
                self.add_kind(kind, place);
            } else {
                self.add_kind(kind, &place.unknown());
            }
        }
    }
}
