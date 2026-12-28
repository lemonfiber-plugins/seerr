//! Seerr's owner put on the media server the household moved to, as the account it already is.

use lemonfiber_ports::http::{Method, Response};
use lemonfiber_ports::service::{Failure, IdentitySource};
use serde::Deserialize;

use super::signing::{self, signing, Account, Server, Signing};
use super::{accounts, asking, linking, plex, Seerr, MAIN_SETTINGS, NO_MEDIA_SERVER, OWNER};

const SIGNED_IN_THROUGH_PLEX: &str = "Seerr is set up on Plex, and its owner cannot be moved from \
     there to another media server";

const AT_THE_FORMER: &str =
    "Seerr still reaches the media server the household left, so its owner \
     was not signed in again";

/// Seerr's owner, as Seerr answers its own key.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Owner {
    #[serde(default)]
    jellyfin_user_id: Option<String>,
    #[serde(default)]
    user_type: Option<u8>,
}

/// Seerr's owner, whom it named in `answered`, held to the media server `source` is: signed
/// in there again where the account it has is another media server's. An owner that is no
/// media server's account is left as it is.
pub(super) async fn owner(
    seerr: &Seerr,
    source: &IdentitySource,
    answered: &Response,
) -> Result<(), Failure> {
    let Signing::Named { server, account } = signing(source)? else {
        return Ok(());
    };
    let owner: Owner = seerr
        .endpoint
        .decode(answered, "Seerr's owner could not be read")?;
    let held = seerr.public_settings().await?.media_server_type;
    if held == Some(plex::PLEX_SERVER_TYPE) {
        return Err(seerr.endpoint.refused(SIGNED_IN_THROUGH_PLEX));
    }
    let Some(id) = owner.jellyfin_user_id else {
        return Ok(());
    };
    let there = match accounts::there(seerr).await {
        Err(_) if held == Some(server.number()) => return Ok(()),
        there => there?,
    };
    if !accounts::holds(&there, &id) {
        return signed_in_again(seerr, server, account, held).await;
    }
    if held == Some(server.number()) {
        Ok(())
    } else if owner.user_type == Some(server.of_an_account()) {
        numbered(seerr, server.number()).await
    } else {
        Err(seerr.endpoint.refused(AT_THE_FORMER))
    }
}

/// The owner signed in as `account` on the `server` Seerr already reaches. Seerr takes it
/// only while it holds no media server, and forgets where it reaches one as it does; so
/// `held` is put back where the sign-in is refused, and the address where it is taken.
async fn signed_in_again(
    seerr: &Seerr,
    server: Server,
    account: Account<'_>,
    held: Option<u8>,
) -> Result<(), Failure> {
    let link = linking::held(seerr).await?;
    let (_, settings) = asking::own_settings(seerr, OWNER).await?;
    numbered(seerr, NO_MEDIA_SERVER).await?;
    let signed_in = signing::again(seerr, server, account, settings.email.as_deref()).await;
    if signed_in.is_err() {
        numbered(seerr, held.unwrap_or(NO_MEDIA_SERVER)).await?;
        return signed_in;
    }
    linking::put_back(seerr, &link).await
}

/// The media server Seerr takes the household's to be, written as its number.
async fn numbered(seerr: &Seerr, number: u8) -> Result<(), Failure> {
    let body = serde_json::json!({ "mediaServerType": number }).to_string();
    let written = seerr.send(Method::Post, MAIN_SETTINGS, Some(body)).await?;
    seerr.endpoint.expect_success(&written)
}
