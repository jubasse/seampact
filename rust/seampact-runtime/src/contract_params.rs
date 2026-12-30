//! The parameters the contract gives where an operation asks a right or a rule, read when a hook first needs them.

use std::fmt;
use std::sync::OnceLock;

use crate::failure::Failure;
use crate::input_place::Place;
use crate::input_value::{InputValue, Invalid};
use crate::issue::{Issues, RequestPart};

/// The parameters of one requirement, of the generated type `Params`.
pub struct ContractParams<Params> {
    /// As the contract writes them, in JSON.
    json: &'static str,
    /// The generated reader of their schema.
    read: fn(&InputValue<'_>, &mut Issues) -> Result<Params, Invalid>,
    value: OnceLock<Params>,
}

impl<Params> ContractParams<Params> {
    /// The parameters `json`, not read yet.
    #[must_use]
    pub const fn new(
        json: &'static str,
        read: fn(&InputValue<'_>, &mut Issues) -> Result<Params, Invalid>,
    ) -> Self {
        Self {
            json,
            read,
            value: OnceLock::new(),
        }
    }

    /// The parameters.
    ///
    /// # Errors
    ///
    /// An unexpected failure when they are not of their schema, which the compiler of the contract refuses.
    pub fn get(&self) -> Result<&Params, Failure> {
        if let Some(params) = self.value.get() {
            return Ok(params);
        }

        let params = self.converted()?;

        Ok(self.value.get_or_init(|| params))
    }

    fn converted(&self) -> Result<Params, Failure> {
        let written = serde_json::from_str(self.json).map_err(Failure::unexpected)?;
        let mut issues = Issues::new();
        // The message below never tells the part, which these parameters have none of.
        let place = Place::Part(RequestPart::Body);
        let params = (self.read)(&InputValue::at(Some(&written), place), &mut issues);

        issues.into_result(params).map_err(|issues| {
            Failure::unexpected(format!(
                "the parameters {} of a requirement do not match their schema (issues at {}). Generate the api again.",
                self.json,
                issues.quoted_pointers()
            ))
        })
    }
}

impl<Params> fmt::Debug for ContractParams<Params> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ContractParams")
            .field("json", &self.json)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intent(value: &InputValue<'_>, issues: &mut Issues) -> Result<String, Invalid> {
        value
            .object(issues)?
            .required("intent", issues, |value, issues| {
                value.text(issues).map(str::to_owned)
            })
    }

    #[test]
    fn the_parameters_are_read_once() -> Result<(), Failure> {
        let params = ContractParams::new(r#"{"intent":"purge"}"#, intent);
        let first = params.get()?;

        assert_eq!(first, "purge");
        assert!(std::ptr::eq(first, params.get()?));

        Ok(())
    }

    #[test]
    fn parameters_off_their_schema_are_an_unexpected_failure() {
        let params = ContractParams::new(r#"{"intent":1}"#, intent);
        let failure = params.get().map(String::as_str);

        assert!(
            matches!(&failure, Err(failure) if format!("{failure:?}").contains("'/intent'")),
            "{failure:?}"
        );
    }
}
