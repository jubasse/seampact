//! The header of a case file: what the server and client suites read the same way.

use seampact_json::{JsonObject, JsonReadError, JsonReadKind, JsonValue};

use crate::{
    HarnessError, NamePattern, ScopedCheck, SuiteProfile, array_at, base_target_of, matching_at,
    object_at, string_at,
};

/// The members of the header, in the order an "unknown member" message lists them.
const HEADER_MEMBERS: [&str; 6] = ["id", "title", "checks", "profiles", "apis", "targets"];
const SCOPED_CHECK_MEMBERS: [&str; 2] = ["id", "targets"];

const CASE_ID: NamePattern = NamePattern {
    source: "^[a-z0-9]+(?:-[a-z0-9]+)*$",
    matches: is_hyphenated_name,
};
const TARGET_NAME: NamePattern = CASE_ID;
const CHECK_ID: NamePattern = NamePattern {
    source: r"^CHK-\d{3}$",
    matches: is_check_id,
};
const API_NAME: NamePattern = NamePattern {
    source: "^[a-z][A-Za-z0-9]*$",
    matches: is_api_name,
};
const PROFILE: NamePattern = NamePattern {
    source: "^(?:default|hand-written|boot|pack:[a-z0-9-]+|adapter:[a-z0-9-]+)$",
    matches: |text| SuiteProfile::parse(text).is_some(),
};

fn is_hyphenated_name(text: &str) -> bool {
    text.split('-').all(|word| {
        !word.is_empty()
            && word
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    })
}

fn is_check_id(text: &str) -> bool {
    text.strip_prefix("CHK-")
        .is_some_and(|digits| digits.len() == 3 && digits.bytes().all(|byte| byte.is_ascii_digit()))
}

fn is_api_name(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_lowercase())
        && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// The header of a case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseHeader {
    /// The case id, also its file name.
    pub id: String,
    /// The title.
    pub title: String,
    /// The checklist ids the case proves.
    pub checks: Vec<ScopedCheck>,
    /// The profiles that run the case; never empty.
    pub profiles: Vec<SuiteProfile>,
    /// The apis the case reaches beyond the usual ones; empty when it names none.
    pub apis: Vec<String>,
    /// The only server targets the case applies to; `None` for every target.
    pub targets: Option<Vec<String>>,
}

impl CaseHeader {
    /// Reads the header of a parsed case file and returns it with the whole case object, from
    /// which the caller reads its `body_members`; any other member is refused. `case_source`
    /// names the file in errors.
    ///
    /// # Errors
    ///
    /// The case is no object, holds an unknown member, or a header member has another form.
    pub fn read<'json>(
        value: &'json JsonValue,
        case_source: &str,
        body_members: &[&str],
    ) -> Result<(Self, &'json JsonObject), HarnessError> {
        Self::read_members(value, body_members).map_err(|fault| HarnessError::Case {
            case_source: case_source.to_owned(),
            fault,
        })
    }

    fn read_members<'json>(
        value: &'json JsonValue,
        body_members: &[&str],
    ) -> Result<(Self, &'json JsonObject), JsonReadError> {
        let allowed: Vec<&str> = HEADER_MEMBERS.iter().chain(body_members).copied().collect();
        let object = object_at(Some(value), "", Some(&allowed))?;

        let id = matching_at(object.get("id"), "/id", CASE_ID)?.to_owned();
        let title = string_at(object.get("title"), "/title")?.to_owned();
        let checks = array_at(object.get("checks"), "/checks")?
            .iter()
            .enumerate()
            .map(|(index, check)| read_check(check, &format!("/checks/{index}")))
            .collect::<Result<_, _>>()?;
        let profiles = read_profiles(object.get("profiles"))?;
        let targets = match object.get("targets") {
            Some(value) => Some(read_names(
                Some(value),
                "/targets",
                TARGET_NAME,
                "a case names at least one target; leave `targets` out for every target",
            )?),
            None => None,
        };
        let apis = match object.get("apis") {
            Some(value) => read_names(
                Some(value),
                "/apis",
                API_NAME,
                "`apis` names at least one api; leave it out otherwise",
            )?,
            None => Vec::new(),
        };
        let header = Self {
            id,
            title,
            checks,
            profiles,
            apis,
            targets,
        };

        Ok((header, object))
    }

    /// Whether the case runs in `profile`: a pack profile also runs the `default` cases, read
    /// through the pack's format.
    #[must_use]
    pub fn runs_in_profile(&self, profile: &SuiteProfile) -> bool {
        self.profiles.contains(profile)
            || (matches!(profile, SuiteProfile::Pack(_))
                && self.profiles.contains(&SuiteProfile::Default))
    }

    /// Why a run of `report_target` refuses the case, `None` when the case applies to it.
    #[must_use]
    pub fn outside_targets_reason(&self, report_target: &str) -> Option<String> {
        let targets = self.targets.as_ref()?;
        let base_target = base_target_of(report_target);

        if targets.iter().any(|target| target == base_target) {
            return None;
        }

        Some(format!("the case applies only to {}", targets.join(", ")))
    }
}

// A list of names of one form, refused with `empty_reason` when it holds none.
fn read_names(
    value: Option<&JsonValue>,
    pointer: &str,
    pattern: NamePattern,
    empty_reason: &str,
) -> Result<Vec<String>, JsonReadError> {
    let names = array_at(value, pointer)?
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let name_pointer = format!("{pointer}/{index}");

            matching_at(Some(name), &name_pointer, pattern).map(str::to_owned)
        })
        .collect::<Result<Vec<_>, _>>()?;

    if names.is_empty() {
        return Err(refused(pointer, empty_reason));
    }

    Ok(names)
}

fn refused(pointer: &str, reason: &str) -> JsonReadError {
    JsonReadError {
        pointer: pointer.to_owned(),
        reason: reason.to_owned(),
        kind: JsonReadKind::Invalid,
    }
}

fn read_check(value: &JsonValue, pointer: &str) -> Result<ScopedCheck, JsonReadError> {
    if matches!(value, JsonValue::String(_)) {
        let id = matching_at(Some(value), pointer, CHECK_ID)?.to_owned();

        return Ok(ScopedCheck { id, targets: None });
    }

    let object = object_at(Some(value), pointer, Some(&SCOPED_CHECK_MEMBERS))?;
    let targets = read_names(
        object.get("targets"),
        &format!("{pointer}/targets"),
        TARGET_NAME,
        "a scoped check names at least one target; write an id alone for every target",
    )?;
    let id = matching_at(object.get("id"), &format!("{pointer}/id"), CHECK_ID)?.to_owned();

    Ok(ScopedCheck {
        id,
        targets: Some(targets),
    })
}

fn read_profiles(value: Option<&JsonValue>) -> Result<Vec<SuiteProfile>, JsonReadError> {
    let names = read_names(
        value,
        "/profiles",
        PROFILE,
        "a case runs in at least one profile",
    )?;

    Ok(names
        .iter()
        .filter_map(|name| SuiteProfile::parse(name))
        .collect())
}
