//! Seerr's owner put on the media server the household moved to, as the account it already is.
//!
//! Seerr takes that sign-in only while it holds no media server, and forgets where it reaches
//! one as it takes it. Holding a media server and no address, it signs anybody in through
//! whatever address they give it, so its sign-in through a media server is closed from before
//! the owner signs in until the address is back. What it held before is noted first, in the
//! adapter's own directory, and a move cut off anywhere is put right from that note.

use std::future::Future;
use std::path::Path;

use lemonfiber_adapter_kit::shared::{Shared, SharedName};
use lemonfiber_ports::http::{Method, Response};
use lemonfiber_ports::service::{Failure, IdentitySource};
use serde::{Deserialize, Serialize};

use super::linking::{self, Held};
use super::signing::{self, signing, Account, Server, Signing};
use super::{
    accounts, asking, offered, plex, Seerr, MAIN_SETTINGS, NO_MEDIA_SERVER, OWNER, OWNER_ONLY,
};

/// The file the adapter keeps what Seerr held before a move in, while one is not done.
const NOTED: &str = "moving.json";

/// The file the adapter keeps what it switched on in Seerr by itself in, until the core has
/// been told.
const UNTOLD: &str = "switched-on.json";

/// What it holds where Seerr's page signs members in through the media server again.
const SIGN_IN_PAGE: &str = "sign-in-page";

const SIGNED_IN_THROUGH_PLEX: &str = "Seerr is set up on Plex, and its owner cannot be moved from \
     there to another media server";

const AT_ANOTHER: &str = "Seerr reaches another media server than the one named, so its owner was \
     not signed in there";

const NOWHERE: &str = "Seerr reaches no media server, so its owner was not signed in; it signs \
     nobody in through one until lemonfiber has pointed it at one again";

const DAMAGED: &str = "nobody can sign in to Seerr through the media server: what it held before \
     its owner was moved is in moving.json, in the Seerr adapter's own directory, and that file \
     cannot be read. Run `lemonfiber seed`: it moves the owner again, and Seerr then signs the \
     household in";

pub(super) const PAGE_ON: &str =
    "what Seerr held before its owner was moved was lost, so its page signs the \
     household in through the media server again, whether or not somebody had switched that off";

const UNNAMED: &str = "Seerr's owner has yet to sign in on the media server it reaches, and no \
     name and password was handed over for that";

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

/// What stands between Seerr's owner and the media server a source names.
pub(super) enum Due {
    /// Nothing: the owner has an account there, or none of any media server's.
    Nothing,
    /// The number Seerr takes that media server for.
    Number,
    /// The owner's own sign-in there, with a name and a password.
    SignIn,
    /// What Seerr's owner is left as they are for.
    Refused(&'static str),
    /// Whether the owner has an account there, which Seerr could not read for this.
    Untold(Failure),
}

/// What Seerr's owner, whom it named in `answered`, is due before they are held to the media
/// server `source` is, which is `server`; nothing is written and nobody signed in.
pub(super) async fn due(
    seerr: &Seerr,
    source: &IdentitySource,
    server: Server,
    answered: &Response,
) -> Result<Due, Failure> {
    let owner: Owner = seerr
        .endpoint
        .decode(answered, "Seerr's owner could not be read")?;
    let held = seerr.public_settings().await?.media_server_type;
    if held == Some(plex::PLEX_SERVER_TYPE) {
        return Ok(Due::Refused(SIGNED_IN_THROUGH_PLEX));
    }
    let Some(id) = owner.jellyfin_user_id else {
        return Ok(Due::Nothing);
    };
    if let Some(why) = elsewhere(seerr, source).await? {
        return Ok(Due::Refused(why));
    }
    let accounts = match accounts::there(seerr).await {
        Ok(accounts) => accounts,
        Err(failure) if held == Some(server.number()) => return Ok(Due::Untold(failure)),
        Err(failure) => return Err(failure),
    };
    Ok(if !accounts::holds(&accounts, &id) {
        Due::SignIn
    } else if held == Some(server.number()) {
        Due::Nothing
    } else if owner.user_type == Some(server.of_an_account()) {
        Due::Number
    } else {
        Due::Refused(AT_ANOTHER)
    })
}

/// Seerr's owner, whom it named in `answered`, held to the media server `source` is: signed
/// in there again where the account it has is another media server's, which takes the name
/// and password `source` carries. An owner that is no media server's account is left as it
/// is, and one Seerr reaches another address for than `source` names is refused.
pub(super) async fn owner(
    seerr: &Seerr,
    source: &IdentitySource,
    answered: &Response,
) -> Result<(), Failure> {
    let Some(server) = signing::server(source)? else {
        return Ok(());
    };
    match due(seerr, source, server, answered).await? {
        Due::Nothing | Due::Untold(_) => Ok(()),
        Due::Number => numbered(seerr, server.number()).await,
        Due::Refused(why) => Err(seerr.endpoint.refused_itself(why)),
        Due::SignIn => match signing(source) {
            Ok(Signing::Named { account, .. }) => {
                signed_in_again(seerr, server, account, None).await
            }
            _ => Err(seerr.endpoint.refused_itself(UNNAMED)),
        },
    }
}

/// Why the owner of a Seerr that reaches another address than `source` names, or none, is
/// left as they are.
async fn elsewhere(
    seerr: &Seerr,
    source: &IdentitySource,
) -> Result<Option<&'static str>, Failure> {
    let named = seerr.reached(&source.at)?;
    let held = seerr.held_server().await?;
    Ok(if held.is(&named) {
        None
    } else if held.ip.is_empty() {
        Some(NOWHERE)
    } else {
        Some(AT_ANOTHER)
    })
}

/// Whether a move was cut off and the note of what Seerr held before it cannot be made out.
pub(super) async fn damaged(seerr: &Seerr) -> bool {
    let _moving = seerr.moving.lock().await;
    before(&seerr.kept)
        .await
        .is_err_and(|why| why.is::<serde_json::Error>())
}

/// Seerr's owner signed in on the media server `source` is, over a note that cannot be made
/// out: `source` says in its place which one Seerr is on and whether it signs members in.
pub(super) async fn anew(seerr: &Seerr, source: &IdentitySource) -> Result<(), Failure> {
    let Signing::Named { server, account } = signing(source)? else {
        return Err(seerr.endpoint.refused_itself(DAMAGED));
    };
    if let Some(why) = elsewhere(seerr, source).await? {
        return Err(seerr.endpoint.refused_itself(why));
    }
    signed_in_again(seerr, server, account, Some(source.members_sign_in)).await
}

/// The owner signed in as `account` on the `server` Seerr already reaches, with what Seerr
/// holds now noted first and put right after, whatever the sign-in came to. Where what it
/// held is lost, `members` says whether its page signs them in, and the note that cannot be
/// made out stays until everything is right.
async fn signed_in_again(
    seerr: &Seerr,
    server: Server,
    account: Account<'_>,
    members: Option<bool>,
) -> Result<(), Failure> {
    let _moving = seerr.moving.lock().await;
    let within = seerr.within();
    let (_, settings) = asking::own_settings(&within, OWNER).await?;
    let main = main_settings(&within).await?;
    let before = Before {
        link: linking::held(&within).await?,
        number: members.map_or(main.media_server_type, |_| server.number()),
        offered: members.unwrap_or(main.media_server_login),
    };
    if members.is_none() {
        kept(seerr, noted(&seerr.kept, &before)).await?;
    }
    let signed_in = match closed(&within).await {
        Ok(()) => signing::again(&within, server, account, settings.email.as_deref()).await,
        Err(failure) => Err(failure),
    };
    let Some(members) = members else {
        let right = put_right(&within, &before).await;
        return signed_in.and(right);
    };
    let reached = reached_again(&within, &before).await;
    signed_in.and(reached)?;
    if members {
        kept(seerr, to_tell(&seerr.kept)).await?;
    }
    put_right(&within, &before).await?;
    if members {
        eprintln!("seerr-adapter: {PAGE_ON}");
    }
    Ok(())
}

/// What a move cut off left undone, put right: nothing where none was, or once the one
/// under way is done.
pub(super) async fn mended(seerr: &Seerr) -> Result<(), Failure> {
    let _moving = seerr.moving.lock().await;
    let before = before(&seerr.kept)
        .await
        .map_err(|why| unread(seerr, &why))?;
    match before {
        Some(before) => put_right(&seerr.within(), &before).await,
        None => Ok(()),
    }
}

/// Seerr reaching and taking a media server as `before` a move, its page signing members in
/// again only once both hold, and then the note of the move taken away.
async fn put_right(seerr: &Seerr, before: &Before) -> Result<(), Failure> {
    reached_again(seerr, before).await?;
    offered(seerr, before.offered).await?;
    kept(seerr, forgotten(&seerr.kept)).await
}

/// What `noting` does in Seerr's own directory, refused with why where it did not come through.
async fn kept(
    seerr: &Seerr,
    noting: impl Future<Output = Result<(), Unnoted>> + Send,
) -> Result<(), Failure> {
    noting
        .await
        .map_err(|why| unnoted(seerr, NOTED, why.as_ref()))
}

/// Seerr reaching the media server it held `before` where it reaches none now, and taking the
/// household's for the one it took it for where no sign-in gave it another; each is tried
/// whether or not the other came through.
async fn reached_again(seerr: &Seerr, before: &Before) -> Result<(), Failure> {
    let reached = match linking::held(seerr).await {
        Ok(held) if held.is_nowhere() => linking::put_back(seerr, &before.link).await,
        Ok(_) => Ok(()),
        Err(failure) => Err(failure),
    };
    let taken = match main_settings(seerr).await {
        Ok(main) if main.media_server_type == NO_MEDIA_SERVER => {
            numbered(seerr, before.number).await
        }
        Ok(_) => Ok(()),
        Err(failure) => Err(failure),
    };
    reached.and(taken)
}

async fn main_settings(seerr: &Seerr) -> Result<Main, Failure> {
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

/// That Seerr's page signs members in again noted in `directory`, for the core to be told.
async fn to_tell(directory: &Path) -> Result<(), Unnoted> {
    let contents = serde_json::to_vec(&[SIGN_IN_PAGE])?;
    Ok(Shared::at(directory)
        .write(&SharedName::new(UNTOLD)?, contents, OWNER_ONLY)
        .await?)
}

/// What the adapter switched on in Seerr by itself and nobody has been told: its page, the
/// one thing it does.
pub(super) fn untold(seerr: &Seerr) -> Vec<String> {
    let page = seerr.kept.join(UNTOLD).exists();
    page.then(|| PAGE_ON.to_owned()).into_iter().collect()
}

/// What of it is among `heard` named no more.
pub(super) async fn told(seerr: &Seerr, heard: &[String]) -> Result<(), Failure> {
    let page = seerr.kept.join(UNTOLD);
    if !page.exists() || !heard.iter().any(|one| one == PAGE_ON) {
        return Ok(());
    }
    tokio::fs::remove_file(page)
        .await
        .map_err(|why| unnoted(seerr, UNTOLD, &why))
}

/// What `directory` holds of a move that was not done, where one was not.
async fn before(directory: &Path) -> Result<Option<Before>, Unnoted> {
    if !tokio::fs::try_exists(directory.join(NOTED)).await? {
        return Ok(None);
    }
    let contents = Shared::at(directory).read(&SharedName::new(NOTED)?).await?;
    Ok(contents
        .map(|contents| serde_json::from_slice(&contents))
        .transpose()?)
}

/// The note in `directory` taken away.
async fn forgotten(directory: &Path) -> Result<(), Unnoted> {
    Ok(tokio::fs::remove_file(directory.join(NOTED)).await?)
}

fn unnoted(
    seerr: &Seerr,
    file: &'static str,
    why: &(dyn std::error::Error + Send + Sync + 'static),
) -> Failure {
    seerr.unkept(NOT_NOTED, file, why)
}

/// Why the note of a move cut off could not be read.
fn unread(seerr: &Seerr, why: &Unnoted) -> Failure {
    if why.is::<serde_json::Error>() {
        seerr.endpoint.refused_itself(DAMAGED)
    } else {
        unnoted(seerr, NOTED, why.as_ref())
    }
}
