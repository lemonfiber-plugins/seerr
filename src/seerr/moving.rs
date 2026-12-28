//! Seerr's owner put on the media server the household moved to, as the account it already is.
//!
//! Seerr takes that sign-in only while it holds no media server, and forgets where it reaches
//! one as it takes it. Holding a media server and no address, it signs anybody in through
//! whatever address they give it, so its sign-in through a media server is closed from before
//! the owner signs in until the address is back. What it held before is noted first, in the
//! adapter's own directory, and a move cut off anywhere is put right from that note.

use std::path::Path;

use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use lemonfiber_ports::http::{Method, Response};
use lemonfiber_ports::service::{Failure, IdentitySource};
use serde::{Deserialize, Serialize};

use super::linking::{self, Held};
use super::signing::{self, signing, Account, Server, Signing};
use super::{accounts, asking, offered, plex, Seerr, MAIN_SETTINGS, NO_MEDIA_SERVER, OWNER};

/// The file the adapter keeps what Seerr held before a move in, while one is not done.
const NOTED: &str = "moving.json";

/// The mode it is written with: the owner's read and write alone, since it holds a key.
const OWNER_ONLY: u32 = 0o600;

const SIGNED_IN_THROUGH_PLEX: &str = "Seerr is set up on Plex, and its owner cannot be moved from \
     there to another media server";

const AT_ANOTHER: &str = "Seerr reaches another media server than the one named, so its owner was \
     not signed in there";

const NOT_NOTED: &str = "what Seerr held before its owner moves could not be kept or read";

/// Seerr's owner, as Seerr answers its own key.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Owner {
    #[serde(default)]
    jellyfin_user_id: Option<String>,
    #[serde(default)]
    user_type: Option<u8>,
}

/// The media server Seerr takes the household's to be, by its number, and whether its page
/// signs anybody in through it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Main {
    media_server_type: u8,
    media_server_login: bool,
}

/// What Seerr held before its owner moves: where it reaches a media server and its key there,
/// the number, and whether its page signed anybody in through it.
#[derive(Deserialize, Serialize)]
struct Before {
    link: Held,
    number: u8,
    offered: bool,
}

/// Seerr's owner, whom it named in `answered`, held to the media server `source` is: signed
/// in there again where the account it has is another media server's. An owner that is no
/// media server's account is left as it is, and one Seerr reaches another address for than
/// `source` names is refused.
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
    if !seerr.holds(&seerr.reached(&source.at)?).await? {
        return Err(seerr.endpoint.refused(AT_ANOTHER));
    }
    let there = match accounts::there(seerr).await {
        Err(_) if held == Some(server.number()) => return Ok(()),
        there => there?,
    };
    if !accounts::holds(&there, &id) {
        return signed_in_again(seerr, server, account).await;
    }
    if held == Some(server.number()) {
        Ok(())
    } else if owner.user_type == Some(server.of_an_account()) {
        numbered(seerr, server.number()).await
    } else {
        Err(seerr.endpoint.refused(AT_ANOTHER))
    }
}

/// The owner signed in as `account` on the `server` Seerr already reaches, with what Seerr
/// holds now noted first and put right after, whatever the sign-in came to.
async fn signed_in_again(
    seerr: &Seerr,
    server: Server,
    account: Account<'_>,
) -> Result<(), Failure> {
    let _moving = seerr.moving.lock().await;
    let within = seerr.within();
    let (_, settings) = asking::own_settings(&within, OWNER).await?;
    let main = main(&within).await?;
    let before = Before {
        link: linking::held(&within).await?,
        number: main.media_server_type,
        offered: main.media_server_login,
    };
    noted(&seerr.kept, &before)
        .await
        .map_err(|why| unnoted(seerr, &why))?;
    let signed_in = match closed(&within).await {
        Ok(()) => signing::again(&within, server, account, settings.email.as_deref()).await,
        Err(failure) => Err(failure),
    };
    let right = put_right(&within, &before).await;
    signed_in.and(right)
}

/// What a move cut off left undone, put right: nothing where none was.
pub(super) async fn mended(seerr: &Seerr) -> Result<(), Failure> {
    if !seerr.kept.join(NOTED).exists() {
        return Ok(());
    }
    let _moving = seerr.moving.lock().await;
    let before = before(&seerr.kept)
        .await
        .map_err(|why| unnoted(seerr, &why))?;
    match before {
        Some(before) => put_right(&seerr.within(), &before).await,
        None => Ok(()),
    }
}

/// Seerr reaching the media server it held `before` where it reaches none now, and taking the
/// household's for the one it took it for where no sign-in gave it another. Its page signs
/// members in again only once both hold; each is tried whether or not the other came through.
async fn put_right(seerr: &Seerr, before: &Before) -> Result<(), Failure> {
    let reached = match linking::held(seerr).await {
        Ok(held) if held.is_nowhere() => linking::put_back(seerr, &before.link).await,
        Ok(_) => Ok(()),
        Err(failure) => Err(failure),
    };
    let taken = match main(seerr).await {
        Ok(main) if main.media_server_type == NO_MEDIA_SERVER => {
            numbered(seerr, before.number).await
        }
        Ok(_) => Ok(()),
        Err(failure) => Err(failure),
    };
    reached.and(taken)?;
    offered(seerr, before.offered).await?;
    forgotten(&seerr.kept)
        .await
        .map_err(|why| unnoted(seerr, &why))
}

async fn main(seerr: &Seerr) -> Result<Main, Failure> {
    let response = seerr.send(Method::Get, MAIN_SETTINGS, None).await?;
    seerr
        .endpoint
        .decode(&response, "the media server Seerr takes could not be read")
}

/// Seerr holding no media server, so it takes its owner's sign-in, and signing nobody in
/// through one from the moment it holds one again.
async fn closed(seerr: &Seerr) -> Result<(), Failure> {
    let body = serde_json::json!({
        "mediaServerType": NO_MEDIA_SERVER,
        "mediaServerLogin": false,
    });
    settled(seerr, &body).await
}

/// The media server Seerr takes the household's to be, written as its number.
async fn numbered(seerr: &Seerr, number: u8) -> Result<(), Failure> {
    settled(seerr, &serde_json::json!({ "mediaServerType": number })).await
}

async fn settled(seerr: &Seerr, body: &serde_json::Value) -> Result<(), Failure> {
    let written = seerr
        .send(Method::Post, MAIN_SETTINGS, Some(body.to_string()))
        .await?;
    seerr.endpoint.expect_success(&written)
}

/// Why what Seerr held before could not be kept or read.
type Unnoted = Box<dyn std::error::Error + Send + Sync>;

/// `before` written into `directory`, readable by its owner alone.
async fn noted(directory: &Path, before: &Before) -> Result<(), Unnoted> {
    let contents = serde_json::to_vec(before)?;
    Ok(Shared::at(directory)
        .write(&SharedName::new(NOTED)?, contents, OWNER_ONLY)
        .await?)
}

/// What `directory` holds of a move that was not done, where one was not.
async fn before(directory: &Path) -> Result<Option<Before>, Unnoted> {
    let contents = Shared::at(directory).read(&SharedName::new(NOTED)?).await?;
    Ok(contents
        .map(|contents| serde_json::from_slice(&contents))
        .transpose()?)
}

/// The note in `directory` taken away.
async fn forgotten(directory: &Path) -> Result<(), Unshared> {
    Shared::at(directory).remove(&SharedName::new(NOTED)?).await
}

fn unnoted(seerr: &Seerr, why: &dyn std::fmt::Display) -> Failure {
    seerr.endpoint.refused(&format!("{NOT_NOTED}: {why}"))
}
