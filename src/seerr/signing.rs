//! Who Seerr signs a household in through, and how its owner signs in there.

use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Credential, Failure, IdentitySource};
use serde::Deserialize;

use super::plex::{self, PLEX};
use super::{unsupported, Reached, Seerr, MAIN_SETTINGS, OWN_ACCOUNT, PUBLIC};

/// Jellyfin, as the stack names its API.
pub const JELLYFIN: &str = "jellyfin";

/// Emby, as the stack names its API.
pub const EMBY: &str = "emby";

const OWNER_EMAIL: &str = "admin@lemonfiber.local";

/// Where Seerr's owner signs in through Jellyfin or Emby.
const SIGN_IN: &str = "/auth/jellyfin";

/// A media server Seerr signs a household in through by a name and a password.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Server {
    /// Jellyfin.
    Jellyfin,
    /// Emby.
    Emby,
}

impl Server {
    /// The one the stack names `protocol`, where it is either.
    fn named(protocol: &str) -> Option<Self> {
        match protocol {
            JELLYFIN => Some(Self::Jellyfin),
            EMBY => Some(Self::Emby),
            _ => None,
        }
    }

    /// The number Seerr holds it under.
    #[must_use]
    pub(super) const fn number(self) -> u8 {
        match self {
            Self::Jellyfin => 2,
            Self::Emby => 3,
        }
    }

    /// The number Seerr holds an account signed in there under.
    #[must_use]
    pub(super) const fn of_an_account(self) -> u8 {
        self.number() + 1
    }
}

/// The administrator Seerr's owner signs in as.
#[derive(Clone, Copy)]
pub(super) struct Account<'a> {
    /// Their name on the media server.
    pub(super) username: &'a str,
    /// Their password there.
    pub(super) password: &'a str,
}

/// How Seerr's owner signs in, from the identity source it is handed.
pub(super) enum Signing<'a> {
    /// An administrator's name and password on a media server.
    Named {
        /// The media server.
        server: Server,
        /// Its administrator.
        account: Account<'a>,
    },
    /// The key Seerr reaches a media server with once its owner is made.
    Keyed(Server, &'a str),
    /// The Plex token Seerr's owner signs in with, or none where the operator signs in
    /// through Plex on Seerr's own page.
    Plex(Option<&'a str>),
}

/// The media server `source` is, by a name and a password on which Seerr's owner signs in, or
/// none for Plex, where they sign in with no password; refused for any other.
pub(super) fn server(source: &IdentitySource) -> Result<Option<Server>, Failure> {
    match source.protocol.0.as_str() {
        PLEX => Ok(None),
        protocol => Server::named(protocol)
            .map(Some)
            .ok_or_else(|| unknown(protocol)),
    }
}

/// The refusal of an identity source spoken to as `protocol`.
fn unknown(protocol: &str) -> Failure {
    unsupported(&format!(
        "it signs a household in through no identity source spoken to as {protocol}"
    ))
}

/// Whether Seerr's setup was finished, as it says to anybody.
#[derive(Deserialize)]
struct SetUp {
    initialized: bool,
}

/// Whether Seerr has an owner: one whose setup was finished has, as it says without a key,
/// and so has one that answers its own key as an account before that. Said to have none only
/// where Seerr says itself that its setup is not finished and refuses its key.
pub(super) async fn owned(seerr: &Seerr) -> Result<bool, Failure> {
    let said = seerr.endpoint.send(&seerr.unkeyed(PUBLIC)).await?;
    let said: SetUp = seerr
        .endpoint
        .decode(&said, "whether Seerr was set up could not be read")?;
    if said.initialized {
        return Ok(true);
    }
    let answered = seerr.send(Method::Get, OWN_ACCOUNT, None).await?;
    match seerr.endpoint.expect_success(&answered) {
        Ok(()) => Ok(true),
        Err(Failure::Unauthorised { .. }) => Ok(false),
        Err(failure) => Err(failure),
    }
}

/// How Seerr's owner signs in through `source`, refused for an identity source or a
/// credential it does not sign in with.
pub(super) fn signing(source: &IdentitySource) -> Result<Signing<'_>, Failure> {
    let protocol = source.protocol.0.as_str();
    if let Some(server) = Server::named(protocol) {
        return match &source.credential {
            Some(Credential::UserPass { username, password }) => Ok(Signing::Named {
                server,
                account: Account { username, password },
            }),
            Some(Credential::ApiKey(key)) if !key.is_empty() => Ok(Signing::Keyed(server, key)),
            _ => Err(unsupported(
                "it signs a household in through Jellyfin or Emby by an administrator's name \
                 and password, and finishes its setup with a key",
            )),
        };
    }
    match (protocol, &source.credential) {
        (PLEX, Some(Credential::ApiKey(token))) if token.is_empty() => {
            Err(unsupported(plex::EMPTY_KEY))
        }
        (PLEX, Some(Credential::ApiKey(token))) => Ok(Signing::Plex(Some(token))),
        (PLEX, None) => Ok(Signing::Plex(None)),
        (PLEX, Some(Credential::UserPass { .. })) => Err(unsupported(
            "it signs a household in through Plex by its owner's token",
        )),
        (other, _) => Err(unknown(other)),
    }
}

/// The sign-in that makes Seerr's owner, naming the media server at `at`.
pub(super) async fn first(
    seerr: &Seerr,
    server: Server,
    account: Account<'_>,
    at: &Reached<'_>,
) -> Result<(), Failure> {
    let body = serde_json::json!({
        "username": account.username,
        "password": account.password,
        "hostname": at.host,
        "port": at.port,
        "useSsl": at.secure,
        "urlBase": at.base,
        "email": OWNER_EMAIL,
        "serverType": server.number(),
    });
    sent(seerr, &body).await
}

/// The sign-in that puts Seerr's owner, known to it at `email`, on the media server it
/// already reaches.
pub(super) async fn again(
    seerr: &Seerr,
    server: Server,
    account: Account<'_>,
    email: Option<&str>,
) -> Result<(), Failure> {
    let body = serde_json::json!({
        "username": account.username,
        "password": account.password,
        "email": email.unwrap_or(OWNER_EMAIL),
        "serverType": server.number(),
    });
    sent(seerr, &body).await
}

async fn sent(seerr: &Seerr, body: &serde_json::Value) -> Result<(), Failure> {
    let signed_in = seerr
        .send(Method::Post, SIGN_IN, Some(body.to_string()))
        .await?;
    seerr.endpoint.expect_success(&signed_in)
}

/// Set whether Seerr's own page offers members sign-in through its media server.
pub(super) async fn offered(seerr: &Seerr, offered: bool) -> Result<(), Failure> {
    let body = serde_json::json!({ "mediaServerLogin": offered }).to_string();
    let written = seerr.send(Method::Post, MAIN_SETTINGS, Some(body)).await?;
    seerr.endpoint.expect_success(&written)
}
