//! An account in Seerr for each member the media server holds, and what the account a member
//! had there before the household moved to another media server hands on to it.

use std::fmt::Write as _;

use lemonfiber_adapter_kit::guarding::Part;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::Failure;
use serde::Deserialize;
use serde_json::Value;

use super::accounts::{self, same_id, same_name, There};
use super::asking::{own_settings, MemberSettings};
use super::members::{administers, every_member, ordinary, MemberResource};
use super::{Seerr, MEMBERS, OWNER};

/// Where Seerr makes an account for each of the media server's it is named.
pub(super) const LINK_MEMBERS: &str = "/user/import-from-jellyfin";

const PASSWORD: &str = "settings/password";

const PASSWORD_BYTES: usize = 32;

/// How many of an account's requests are read at a time.
const WAITING_PAGE: usize = 100;

/// How Seerr marks a request nobody has decided.
const WAITING: u8 = 1;

/// What an account left behind is known by while it hands on what it holds, and once it has.
const HANDING_ON: &str = "moving";
const HANDED_ON: &str = "left";

/// The fields of a request Seerr writes anew each time it writes who asked.
const WRITTEN_ANEW: [&str; 5] = [
    "serverId",
    "profileId",
    "rootFolder",
    "languageProfileId",
    "tags",
];

#[derive(Deserialize)]
struct Asked {
    #[serde(default)]
    results: Vec<Value>,
}

/// An account in Seerr for each of `members`, the media server's ids for them, holding what
/// the one account they left behind held.
pub(super) async fn linked(seerr: &Seerr, members: &[String]) -> Result<(), Failure> {
    let held = every_member(seerr, "the accounts Seerr holds could not be read").await?;
    let there = accounts::there(seerr).await?;
    let missing: Vec<&String> = members
        .iter()
        .filter(|id| !held.iter().any(|one| is(one, id)))
        .collect();
    let left: Vec<&MemberResource> = held.iter().filter(|one| behind(one, &there)).collect();
    for one in &left {
        let named = members.iter().any(|id| {
            there
                .iter()
                .any(|account| same_id(&account.id, id) && goes_by(one, &account.username))
        });
        if named && !marked(one, HANDING_ON) {
            known_by(seerr, one.id, HANDING_ON).await?;
        }
    }
    if !missing.is_empty() {
        let body = serde_json::json!({ "jellyfinUserIds": missing }).to_string();
        let written = seerr.send(Method::Post, LINK_MEMBERS, Some(body)).await?;
        seerr.endpoint.expect_success(&written)?;
    }
    let mut outcome = Ok(());
    for id in members {
        if let Some(from) = before(id, &left, &there) {
            outcome = outcome.and(handed_on(seerr, id, from).await);
        }
    }
    outcome
}

/// Whether `account` is the one Seerr holds for the media server's `id`.
fn is(account: &MemberResource, id: &str) -> bool {
    account
        .media_server_id
        .as_deref()
        .is_some_and(|held| same_id(held, id))
}

/// Whether `account` goes by `name` on its media server.
fn goes_by(account: &MemberResource, name: &str) -> bool {
    account
        .media_server_name
        .as_deref()
        .is_some_and(|held| same_name(held, name))
}

/// Whether `account` is a member's at a media server other than the one holding `there`, and
/// has not handed on what it holds.
fn behind(account: &MemberResource, there: &[There]) -> bool {
    account.id != OWNER
        && !administers(account.permissions)
        && !marked(account, HANDED_ON)
        && account
            .media_server_id
            .as_deref()
            .is_some_and(|id| !accounts::holds(there, id))
}

/// The account of `left` that was the member's `there` holds as `id`: the only one by their
/// name, where nobody else `there` goes by it.
fn before<'a>(
    id: &str,
    left: &[&'a MemberResource],
    there: &[There],
) -> Option<&'a MemberResource> {
    let name = &there.iter().find(|one| same_id(&one.id, id))?.username;
    let namesakes = there
        .iter()
        .filter(|one| same_name(&one.username, name))
        .count();
    let mut known = left.iter().filter(|one| goes_by(one, name));
    let only = known.next()?;
    (namesakes == 1 && known.next().is_none()).then_some(*only)
}

/// What the account `from` may ask for, its limits and its requests still waiting, held by
/// the account of the media server's `id` instead, and `from` closed.
///
/// The requests go while the account is held to no limit, since Seerr charges each to it as
/// it takes it, so it may ask for nothing from before its limits go until they are back,
/// which they are whatever became of the requests. `from` is marked as done last, so a call
/// cut off is made again whole. A request Seerr refuses to move stays with `from` and is
/// named.
async fn handed_on(seerr: &Seerr, id: &str, from: &MemberResource) -> Result<(), Failure> {
    let Some(to) = seerr
        .member(id, "the account Seerr made could not be read")
        .await?
    else {
        return Err(seerr
            .endpoint
            .refused_itself("Seerr made no account for a member it was named"));
    };
    if to.id == OWNER || administers(to.permissions) {
        return Ok(());
    }
    let (_, before) = own_settings(seerr, from.id).await?;
    let (path, mut own) = own_settings(seerr, to.id).await?;
    if marked(&to, HANDED_ON) {
        own.email = to.media_server_name.clone();
    }
    let member = to.id.to_string();
    let besides = to.permissions & !ordinary(u64::MAX);
    seerr.set_permissions(&member, besides).await?;
    let own = own.unlimited();
    let unlimited = settled(seerr, &path, &own).await;
    let moved = if unlimited.is_ok() {
        every_one_taken_over(seerr, from.id, to.id).await
    } else {
        Ok(Vec::new())
    };
    let limited = settled(seerr, &path, &own.limited_as(&before)).await;
    unlimited.and(limited)?;
    seerr
        .set_permissions(&member, besides | ordinary(from.permissions))
        .await?;
    let stayed = moved?;
    closed(seerr, from.id).await?;
    if stayed.is_empty() {
        return Ok(());
    }
    let mut parts = vec![Part::Own(
        "what a member had asked for did not all come along, and stays with the account they \
         left: request ",
    )];
    for (at, request) in stayed.into_iter().enumerate() {
        if at > 0 {
            parts.push(Part::Own(", "));
        }
        parts.push(Part::Number(request));
    }
    Err(seerr.endpoint.refused_saying(&parts))
}

/// Every request of the account `from` nobody has decided, asked by the account `to` instead,
/// and the numbers of those Seerr refused to move. One that did not reach Seerr fails the
/// whole, once the rest have gone.
async fn every_one_taken_over(seerr: &Seerr, from: i64, to: i64) -> Result<Vec<u64>, Failure> {
    let mut stayed = Vec::new();
    let mut outcome = Ok(());
    for request in waiting(seerr, from).await? {
        match taken_over(seerr, &request, to).await {
            Err(Failure::Refused { .. } | Failure::Unauthorised { .. }) => {
                stayed.push(
                    request
                        .get("id")
                        .and_then(Value::as_u64)
                        .unwrap_or_default(),
                );
            }
            moved => outcome = outcome.and(moved),
        }
    }
    outcome.map(|()| stayed)
}

/// Every request of the account `id` nobody has decided.
async fn waiting(seerr: &Seerr, id: i64) -> Result<Vec<Value>, Failure> {
    let mut waiting = Vec::new();
    let mut skip = 0;
    loop {
        let path = format!("{MEMBERS}/{id}/requests?take={WAITING_PAGE}&skip={skip}");
        let response = seerr.send(Method::Get, &path, None).await?;
        let page: Asked = seerr
            .endpoint
            .decode(&response, "what a member had asked for could not be read")?;
        let on_this_page = page.results.len();
        waiting.extend(
            page.results.into_iter().filter(|one| {
                one.get("status").and_then(Value::as_u64) == Some(u64::from(WAITING))
            }),
        );
        if on_this_page < WAITING_PAGE {
            return Ok(waiting);
        }
        skip += WAITING_PAGE;
    }
}

/// `request` asked by the account `to` instead, all else about it as it stands.
async fn taken_over(seerr: &Seerr, request: &Value, to: i64) -> Result<(), Failure> {
    let field = |name: &str| request.get(name).cloned().unwrap_or_default();
    let seasons: Vec<Value> = request
        .get("seasons")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|season| season.get("seasonNumber").cloned())
        .collect();
    let written_anew = WRITTEN_ANEW
        .map(|name| (name, field(name)))
        .into_iter()
        .filter(|(_, held)| !held.is_null());
    let body: serde_json::Map<String, Value> =
        [("mediaType", field("type")), ("userId", Value::from(to))]
            .into_iter()
            .chain(written_anew)
            .chain((!seasons.is_empty()).then_some(("seasons", Value::Array(seasons))))
            .map(|(name, held)| (name.to_owned(), held))
            .collect();
    let path = format!("/request/{}", field("id"));
    let written = seerr
        .send(Method::Put, &path, Some(Value::Object(body).to_string()))
        .await?;
    seerr.endpoint.expect_success(&written)
}

/// The account `id` asking for nothing any more and signed in as by nobody, its password one
/// nobody was told.
async fn closed(seerr: &Seerr, id: i64) -> Result<(), Failure> {
    let Some(bytes) = seerr
        .random
        .bytes(PASSWORD_BYTES)
        .filter(|bytes| bytes.len() == PASSWORD_BYTES)
    else {
        return Err(seerr.endpoint.refused_itself(
            "the system gave no randomness, so an account left behind was not closed",
        ));
    };
    let password = bytes.iter().fold(String::new(), |mut password, byte| {
        let _ = write!(password, "{byte:02x}");
        password
    });
    seerr.set_permissions(&id.to_string(), 0).await?;
    let body = serde_json::json!({ "newPassword": password }).to_string();
    let path = format!("{MEMBERS}/{id}/{PASSWORD}");
    let written = seerr.send(Method::Post, &path, Some(body)).await?;
    seerr.endpoint.expect_success(&written)?;
    known_by(seerr, id, HANDED_ON).await
}

/// The address an account left behind is known by as `mark`, leaving its own free: Seerr
/// takes each address once.
fn address(mark: &str, id: i64) -> String {
    format!("{mark}-{id}@lemonfiber.invalid")
}

/// Whether `account` is known by `mark`.
fn marked(account: &MemberResource, mark: &str) -> bool {
    account.email.as_deref() == Some(address(mark, account.id).as_str())
}

/// The account `id` known by `mark`, all else it is held to as it stands.
async fn known_by(seerr: &Seerr, id: i64, mark: &str) -> Result<(), Failure> {
    let (path, mut own) = own_settings(seerr, id).await?;
    own.email = Some(address(mark, id));
    settled(seerr, &path, &own).await
}

/// `own` written as what the account at `path` is held to.
async fn settled(seerr: &Seerr, path: &str, own: &MemberSettings) -> Result<(), Failure> {
    let body = serde_json::to_string(own).unwrap_or_default();
    let written = seerr.send(Method::Post, path, Some(body)).await?;
    seerr.endpoint.expect_success(&written)
}
