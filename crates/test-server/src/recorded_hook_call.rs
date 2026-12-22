//! One hook call a sample app records, read the same way from a case and from the control route.

use seampact_json::{JsonReadError, JsonValue};
use seampact_test_harness::{array_at, object_at, string_at};

use crate::member_checks::whole_number_at;

const HOOK_CALL_MEMBERS: [&str; 3] = ["hook", "operation", "bucket"];
const BUCKET_MEMBERS: [&str; 4] = ["id", "values", "limit", "windowMs"];

/// The hook's name, the operation it ran for and the bucket of a throttle call.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedHookCall {
    /// The hook.
    pub hook: String,
    /// The operation the hook ran for.
    pub operation: String,
    /// The throttle bucket a decide call received (CHK-015).
    pub bucket: Option<RecordedBucket>,
}

/// A throttle bucket; the key digest is left out, each target computes it its own way.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedBucket {
    /// The bucket id.
    pub id: String,
    /// The values of its key sources, in declared order.
    pub values: Vec<JsonValue>,
    /// The limit, when the contract declares it.
    pub limit: Option<i64>,
    /// The window in milliseconds, when the contract declares it.
    pub window_ms: Option<i64>,
}

impl RecordedHookCall {
    pub(crate) fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let call = object_at(Some(value), pointer, Some(&HOOK_CALL_MEMBERS))?;
        let hook = string_at(call.get("hook"), &format!("{pointer}/hook"))?.to_owned();
        let operation =
            string_at(call.get("operation"), &format!("{pointer}/operation"))?.to_owned();
        let bucket = call
            .get("bucket")
            .map(|bucket| RecordedBucket::read(bucket, &format!("{pointer}/bucket")))
            .transpose()?;

        Ok(Self {
            hook,
            operation,
            bucket,
        })
    }
}

impl RecordedBucket {
    fn read(value: &JsonValue, pointer: &str) -> Result<Self, JsonReadError> {
        let bucket = object_at(Some(value), pointer, Some(&BUCKET_MEMBERS))?;
        let id = string_at(bucket.get("id"), &format!("{pointer}/id"))?.to_owned();
        let values = array_at(bucket.get("values"), &format!("{pointer}/values"))?.to_vec();
        let integer = |name: &str| {
            bucket
                .get(name)
                .map(|number| {
                    whole_number_at(
                        Some(number),
                        &format!("{pointer}/{name}"),
                        i64::MIN..=i64::MAX,
                        "the value is an integer",
                    )
                })
                .transpose()
        };
        let limit = integer("limit")?;
        let window_ms = integer("windowMs")?;

        Ok(Self {
            id,
            values,
            limit,
            window_ms,
        })
    }
}
