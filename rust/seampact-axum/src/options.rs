//! What an app sets on its generated router.

use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::ConnectInfo;
use axum::http::request::Parts;
use seampact_runtime::{ApiContract, BootCheck, UrlForm};

use crate::VERSION;

type ClientAddress = dyn Fn(&Parts) -> Option<String> + Send + Sync;

/// The options of a generated router. The defaults suit an app without a proxy whose contract writes relative URLs.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct Options {
    public_origin: Option<String>,
    client_address: Option<Arc<ClientAddress>>,
}

impl Options {
    /// The defaults.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            public_origin: None,
            client_address: None,
        }
    }

    /// The origin clients call, such as `https://api.example.com`, for a contract that writes absolute URLs.
    #[must_use]
    pub fn with_public_origin(mut self, origin: impl Into<String>) -> Self {
        self.public_origin = Some(origin.into());

        self
    }

    /// How to find the address of the client, which a throttle counts by. An app behind a proxy sets it.
    ///
    /// Without it, the address is the one of the connection, which axum gives only to an app served with
    /// `into_make_service_with_connect_info::<SocketAddr>()`.
    #[must_use]
    pub fn with_client_address(
        mut self,
        client_address: impl Fn(&Parts) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.client_address = Some(Arc::new(client_address));

        self
    }

    /// The address of the client of a request; none when nothing tells it.
    #[must_use]
    pub fn client_address(&self, parts: &Parts) -> Option<String> {
        match &self.client_address {
            Some(client_address) => client_address(parts),
            None => peer_address(parts),
        }
    }

    /// Starts the boot check of an api with the versions of both crates and these options.
    pub fn boot_check(
        &self,
        api: &ApiContract,
        generator_version: &'static str,
        urls: UrlForm,
    ) -> BootCheck {
        let mut check = BootCheck::new(api, generator_version);
        check.crate_version(env!("CARGO_PKG_NAME"), VERSION);
        check.public_origin(urls, self.public_origin.as_deref());

        check
    }
}

/// The address without its port, which changes with each connection.
fn peer_address(parts: &Parts) -> Option<String> {
    let ConnectInfo(peer) = parts.extensions.get::<ConnectInfo<SocketAddr>>()?;

    Some(peer.ip().to_string())
}

impl fmt::Debug for Options {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Options")
            .field("public_origin", &self.public_origin)
            .field("has_client_address", &self.client_address.is_some())
            .finish()
    }
}
