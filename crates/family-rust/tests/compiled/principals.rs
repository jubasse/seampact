// Runs the generated readers of a principal. A module beside `validate` holds this file, as the router does, since
// they are private to the module of the api.

use std::error::Error;

use ::seampact_runtime::IdentityContract;
use serde_json::json;

use super::schemas::{UserPrincipal, WebhookCaller, WebhookPlan, WebhookSender};

const STRIPE: IdentityContract = IdentityContract::new("stripe", "WebhookCaller", &[]);
const USER: IdentityContract = IdentityContract::new("user", "UserPrincipal", &[]);
const SECRET: &str = "s3cret";

type TestResult = Result<(), Box<dyn Error>>;

fn caller(signing_secret: &str, seats: i64) -> WebhookCaller {
    WebhookCaller {
        account: "acct_1".to_owned(),
        signing_secret: Some(signing_secret.to_owned()),
        plans: vec![WebhookPlan::Yearly],
        senders: vec![WebhookSender { seats }],
    }
}

#[test]
fn a_principal_of_its_schema_is_the_json_the_boundary_goes_on_with() -> TestResult {
    let principal = caller("long enough", 3);
    let checked = STRIPE
        .checked_principal(&principal, WebhookCaller::from_input)
        .map_err(|failure| format!("{failure:?}"))?;

    assert_eq!(
        checked,
        json!({
            "account": "acct_1",
            "signingSecret": "long enough",
            "plans": ["yearly"],
            "senders": [{ "seats": 3 }],
        })
    );

    Ok(())
}

#[test]
fn a_principal_off_its_schema_is_reported_by_its_pointers_alone() {
    let failure = STRIPE
        .checked_principal(&caller(SECRET, 0), WebhookCaller::from_input)
        .err();
    let shown = format!("{failure:?}");

    assert!(
        shown.contains("(issues at '/signingSecret', '/senders/0/seats')"),
        "{shown}"
    );
    assert!(!shown.contains(SECRET), "{shown}");
}

#[test]
fn an_identity_s_principal_is_held_to_the_formats_of_its_members() {
    let principal = UserPrincipal {
        user_id: "no uuid".to_owned(),
    };
    let shown = format!(
        "{:?}",
        USER.checked_principal(&principal, UserPrincipal::from_input)
    );

    assert!(shown.contains("(issues at '/userId')"), "{shown}");
    assert!(!shown.contains("no uuid"), "{shown}");
}
