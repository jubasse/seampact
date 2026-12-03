//! The `client` descriptor the front targets read.

use seampact_family_fetch_client::AXIOS;
use seampact_json::JsonValue;
use seampact_target::{ClientErrorStyle, Descriptor, Generator, LinkStyle};
use seampact_target_testing::{TestResult, reference_ir_with};

#[test]
fn describes_the_exports_the_error_style_and_the_method_of_every_operation() -> TestResult {
    let ir = reference_ir_with("tasks", |_| Ok(()))?;

    for (written, style) in [
        ("result", ClientErrorStyle::Result),
        ("throw", ClientErrorStyle::Throw),
    ] {
        let options = JsonValue::object([("errorStyle", JsonValue::text(written))]);
        let described =
            Generator::describe(&AXIOS, &ir, &options).map_err(|failure| format!("{failure:?}"))?;
        let Some(Descriptor::Client(client)) = described.client else {
            return Err("no client descriptor".into());
        };

        assert_eq!(client.style, LinkStyle::Fetch);
        assert_eq!(client.error_style, style);
        assert_eq!(client.exports.createClient.module, "index");
        assert_eq!(client.exports.ContractError.export, "ContractError");
        assert_eq!(client.operations.len(), ir.operations.len());
        assert_eq!(client.operations["getTask"].method, "getTask");
    }

    Ok(())
}
