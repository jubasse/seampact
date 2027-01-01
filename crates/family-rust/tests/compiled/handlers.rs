//! Compiled by `schemas_module.rs` beside the generated module: the handlers of one resource, as an app writes them and
//! as the boundary calls them.

use std::error::Error;
use std::future::Future;
use std::pin::{Pin, pin};
use std::task::{Context, Poll, Waker};

use generated_schemas::access::handlers::ChannelsEndpoints;
use generated_schemas::access::operations::{
    GetChannelContext, GetChannelErrors, GetChannelInput, GetChannelPath, GetChannelResult,
    ListChannelsContext, ListChannelsErrors, ListChannelsInput, ListChannelsResult,
};
use generated_schemas::access::schemas::{Channel, UserPrincipal};

/// The app's own value of the scope `channel`.
#[derive(Clone)]
struct OpenChannel {
    name: String,
}

struct AppError;

impl From<AppError> for GetChannelErrors {
    fn from(AppError: AppError) -> Self {
        Self::ApiNotFound
    }
}

struct App;

impl App {
    fn channel(&self, channel_id: String, name: String) -> Result<Channel, AppError> {
        if name.is_empty() {
            return Err(AppError);
        }

        Ok(Channel { channel_id, name })
    }
}

impl ChannelsEndpoints for App {
    type ChannelScope = OpenChannel;

    async fn get_channel(
        &self,
        context: GetChannelContext<OpenChannel>,
        input: GetChannelInput,
    ) -> Result<GetChannelResult, GetChannelErrors> {
        let name = format!(
            "{}{}",
            context.channel_scope.name, context.principal.user_id
        );
        let channel = self.channel(input.path.channel_id, name)?;

        Ok(channel.into())
    }

    async fn list_channels(
        &self,
        _: ListChannelsContext,
        _: ListChannelsInput,
    ) -> Result<ListChannelsResult, ListChannelsErrors> {
        Err(ListChannelsErrors::ApiUnauthenticated)
    }
}

/// Calls the handler from code that knows only the trait, in a future that another thread may poll.
fn answer<Api: ChannelsEndpoints>(
    api: &Api,
    channel_scope: Api::ChannelScope,
    user_id: &str,
) -> Result<Result<GetChannelResult, GetChannelErrors>, Box<dyn Error>> {
    let context = GetChannelContext {
        principal: UserPrincipal {
            user_id: user_id.to_owned(),
        },
        channel_scope,
    };
    let input = GetChannelInput {
        path: GetChannelPath {
            channel_id: "c1".to_owned(),
        },
    };
    let mut call: Pin<&mut (dyn Future<Output = _> + Send)> = pin!(api.get_channel(context, input));

    match call.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(answer) => Ok(answer),
        Poll::Pending => Err("the handler waits".into()),
    }
}

#[test]
fn a_handler_gets_the_caller_the_scope_and_the_input() -> Result<(), Box<dyn Error>> {
    let open_channel = OpenChannel {
        name: "general of ".to_owned(),
    };
    let result = answer(&App, open_channel, "ada")?.map_err(|error| format!("{error:?}"))?;

    assert_eq!(
        result,
        Channel {
            channel_id: "c1".to_owned(),
            name: "general of ada".to_owned(),
        }
        .into()
    );

    Ok(())
}

#[test]
fn an_error_of_the_app_becomes_one_the_contract_declares() -> Result<(), Box<dyn Error>> {
    let nameless = OpenChannel {
        name: String::new(),
    };

    assert!(matches!(
        answer(&App, nameless, "")?,
        Err(GetChannelErrors::ApiNotFound)
    ));

    Ok(())
}
