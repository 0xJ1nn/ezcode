//! Why a model cannot be reached, and why a server cannot start.

use std::io;

use ez_tools::NO_CLIENT;
use thiserror::Error;

/// Why a provider cannot be connected.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConnectError {
    /// Nothing was picked yet.
    #[error("no model picked; use /models, or --model provider/model")]
    NoModel,
    /// A provider that needs a key has none.
    #[error("No API key for `{provider}`. Add one with /login{}", export(.variable.as_deref()))]
    NoKey {
        /// Whose key it is.
        provider: String,
        /// The variable its key is read from.
        variable: Option<String>,
    },
    /// Neither the config nor the catalog says where the provider is.
    #[error(
        "ez does not know where {provider} is; set providers.{provider}.base_url in config.jsonc, or pass --base-url <url>"
    )]
    NoAddress {
        /// The provider without one.
        provider: String,
    },
    /// The address cannot be read. It is not repeated, for it can hold a password.
    #[error("the address of {provider} is not a valid URL")]
    BadAddress {
        /// Whose address it is.
        provider: String,
    },
    /// The key would travel where others can read it.
    #[error("refusing to send the {provider} key over plain http to {host}; use https or a local address")]
    PlainHttp {
        /// Whose key it is.
        provider: String,
        /// Only the host: an address can hold a password.
        host: String,
    },
    /// This computer cannot make connections.
    #[error("{NO_CLIENT}")]
    NoClient,
}

/// How to give the key without `/login`.
fn export(variable: Option<&str>) -> String {
    variable.map_or_else(|| ".".to_owned(), |variable| format!(", or export {variable}."))
}

/// Why the server cannot start.
#[derive(Debug, Error)]
#[error("{doing}")]
pub struct ServeError {
    /// What it could not do.
    doing: &'static str,
    source: io::Error,
}

impl ServeError {
    /// For `map_err`: says what was being done.
    pub(crate) fn at(doing: &'static str) -> impl FnOnce(io::Error) -> Self {
        move |source| Self { doing, source }
    }
}
