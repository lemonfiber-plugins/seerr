//! Seerr, the request service, asked through its own API with the key lemonfiber wrote for
//! this adapter.

use std::collections::BTreeSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use lemonfiber_adapter_kit::credential::Holding;
use lemonfiber_adapter_kit::endpoint::Endpoint;
use lemonfiber_adapter_kit::guarding::own;
use lemonfiber_adapter_kit::shared::Unshared;
use lemonfiber_ports::http::{Http, Method, Request, Response, JSON};
use lemonfiber_ports::media::Kind;
use lemonfiber_ports::random::Random;
use lemonfiber_ports::service::{
    Arrivals, Failure, FulfilmentTarget, HouseholdRequest, IdentitySource, MediaServerLink,
    Occasion, RegisteredTarget, Requesting, Requests, TargetFiling, Telling,
};
use serde::Deserialize;
use tokio::sync::Mutex;

mod accounts;
mod addressing;
mod arriving;
mod asking;
mod carrying;
mod linking;
pub mod listing;
mod members;
mod moving;
mod notices;
mod plex;
mod records;
mod routing;
mod searching;
mod sessions;
mod signing;
mod targets;

use members::{approves_own, MemberResource, MEMBERS, NOT_FOUND};
use moving::Due;
pub use plex::PLEX;
use records::{RequestPage, RequestRecord, REQUEST_PAGE};
use signing::{offered, signing, Signing};
pub use signing::{EMBY, JELLYFIN};

/// What every failure is blamed on.
pub const SERVICE: &str = "seerr";

const API: &str = "/api/v1";

const KEY_HEADER: &str = "X-Api-Key";

const ACTING_AS: &str = "X-API-User";

const CONTENT_TYPE: &str = "Content-Type";

const STATUS: &str = "/status";

/// What Seerr says of itself to anybody.
const PUBLIC: &str = "/settings/public";

/// The account Seerr answers a call as.
const OWN_ACCOUNT: &str = "/auth/me";

const PLAIN: u16 = 80;

const SECURE: u16 = 443;

const NO_MEDIA_SERVER: u8 = 4;

/// The mode of a file the adapter keeps for itself: its owner's read and write alone.
const OWNER_ONLY: u32 = 0o600;

/// The account Seerr gives its owner.
const OWNER: i64 = 1;

/// Where Seerr holds the Jellyfin or the Emby it reaches.
const HELD_SERVER: &str = "/settings/jellyfin";

/// Where Seerr's main settings are read and written.
const MAIN_SETTINGS: &str = "/settings/main";

/// The app name Seerr files the media server key it mints on its first sign-in under.
const MINTED_AS: &str = "Seerr";

const OWNER_FROM_A_SIGN_IN: &str =
    "it makes its owner only from a Jellyfin or an Emby administrator's name and password";

const FINISHED_WITH_A_KEY: &str =
    "it finishes its setup through Jellyfin or Emby with a key, never an administrator's \
     password";

const UNSIGNED: &str = "Seerr holds no media server yet, and only its owner's sign-in names one";

const HELD_ELSEWHERE: &str = "Seerr already holds a media server other than the one lemonfiber \
     names, so its setup is left unfinished";

const OCCASION_BITS: [(Occasion, u32); 6] = [
    (Occasion::Received, 2),
    (Occasion::Approved, 4),
    (Occasion::Arrived, 8),
    (Occasion::Failed, 16),
    (Occasion::Declined, 64),
    (Occasion::ApprovedByPolicy, 128),
];

const LONGEST_NUMBER: usize = 19;

const IDENTITY_DIGITS: usize = 32;

const IDENTITY_DASHES: usize = 4;

const WEBPUSH: &str = "/settings/notifications/webpush";

const LONGEST_HOST: usize = 253;

const BASE_MARKS: &[u8] = b"-._~/";

const NOT_AN_ADDRESS: &str =
    "that is not an address Seerr can be told: a host, a port and a plain path";

struct Reached<'a> {
    secure: bool,
    host: &'a str,
    port: u16,
    base: String,
}

fn taken_apart(server_url: &str) -> Option<Reached<'_>> {
    let (secure, rest) = server_url
        .strip_prefix("https://")
        .map(|rest| (true, rest))
        .or_else(|| server_url.strip_prefix("http://").map(|rest| (false, rest)))?;
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    let assumed = if secure { SECURE } else { PLAIN };
    let (host, port) = if authority.starts_with('[') {
        let (host, after) = authority.split_at(authority.find(']')? + 1);
        let port = if after.is_empty() {
            assumed
        } else {
            after.strip_prefix(':')?.parse().ok()?
        };
        (host, port)
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, port.parse().ok()?),
            None => (authority, assumed),
        }
    };
    let path = path.trim_end_matches('/');
    let base = if path.is_empty() {
        String::new()
    } else {
        format!("/{path}")
    };
    an_address(host, port, &base).then_some(Reached {
        secure,
        host,
        port,
        base,
    })
}

fn an_address(host: &str, port: u16, base: &str) -> bool {
    port != 0 && a_host(host) && a_base(base)
}

fn a_host(host: &str) -> bool {
    if let Some(inside) = host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        return inside.contains(':')
            && inside
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b':' || byte == b'.');
    }
    (1..=LONGEST_HOST).contains(&host.len())
        && !host.starts_with(['-', '.'])
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.')
}

fn a_base(base: &str) -> bool {
    base.is_empty()
        || (base.starts_with('/')
            && !base.ends_with('/')
            && base
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || BASE_MARKS.contains(&byte))
            && base
                .split('/')
                .skip(1)
                .all(|segment| !matches!(segment, "" | "." | "..")))
}

fn telling(enabled: bool, bits: u32) -> Telling {
    let named = OCCASION_BITS.iter().fold(0, |field, (_, bit)| field | bit);
    Telling {
        enabled,
        occasions: OCCASION_BITS
            .iter()
            .filter(|(_, bit)| bits & bit != 0)
            .map(|&(occasion, _)| occasion)
            .collect(),
        others: bits & !named != 0,
    }
}

fn bits(occasions: &BTreeSet<Occasion>) -> u32 {
    OCCASION_BITS
        .iter()
        .filter(|(occasion, _)| occasions.contains(occasion))
        .fold(0, |field, (_, bit)| field | bit)
}

/// A client for one Seerr, presenting the key `held` supplies on every call.
pub struct Seerr {
    http: Arc<dyn Http>,
    endpoint: Arc<Endpoint>,
    held: Arc<dyn Holding>,
    kept: PathBuf,
    /// Seerr's own configuration directory.
    shared: PathBuf,
    random: Arc<dyn Random>,
    /// Held while its owner moves to another media server, or a move cut off is put right.
    moving: Arc<Mutex<()>>,
    /// Whether a call puts a move cut off right first: not one that move makes itself.
    mends: bool,
}

impl Seerr {
    /// The Seerr reached at `base` over `http`, asked with the key `held` supplies, the
    /// adapter keeping what it keeps of Seerr's route out of the machine in `kept`, finding
    /// Seerr's own configuration directory at `shared` and making what it makes from `random`.
    #[must_use]
    pub fn new(
        http: Arc<dyn Http>,
        base: impl Into<String>,
        held: Arc<dyn Holding>,
        kept: &Path,
        shared: &Path,
        random: Arc<dyn Random>,
    ) -> Self {
        Self {
            endpoint: Arc::new(Endpoint::new(Arc::clone(&http), base, SERVICE)),
            http,
            held,
            kept: kept.to_path_buf(),
            shared: shared.to_path_buf(),
            random,
            moving: Arc::new(Mutex::new(())),
            mends: true,
        }
    }

    /// This Seerr as the move of its owner asks it, whose calls wait for no move.
    fn within(&self) -> Self {
        Self {
            http: Arc::clone(&self.http),
            endpoint: Arc::clone(&self.endpoint),
            held: Arc::clone(&self.held),
            kept: self.kept.clone(),
            shared: self.shared.clone(),
            random: Arc::clone(&self.random),
            moving: Arc::clone(&self.moving),
            mends: false,
        }
    }

    /// What a move of Seerr's owner that was cut off left undone, put right: nothing where
    /// none was cut off.
    ///
    /// # Errors
    ///
    /// The [`Failure`] it stopped at. Its note stays, and the next call tries again.
    pub async fn mended(&self) -> Result<(), Failure> {
        moving::mended(self).await
    }

    /// Whether Seerr answers its status, which it serves without a key.
    pub async fn answers(&self) -> bool {
        self.http
            .send(&self.asking_status())
            .await
            .is_ok_and(|response| response.is_success())
    }

    /// Whether anything stands where Seerr answers: any answer at all, or a connection taken.
    async fn still_there(&self) -> bool {
        self.http
            .send(&self.asking_status())
            .await
            .map_or_else(|unreached| unreached.connected, |_| true)
    }

    /// The request for Seerr's status.
    fn asking_status(&self) -> Request {
        self.unkeyed(STATUS)
    }

    /// The request for what Seerr serves at `path` without a key.
    fn unkeyed(&self, path: &str) -> Request {
        Request {
            method: Method::Get,
            url: self.endpoint.url(&format!("{API}{path}")),
            headers: Vec::new(),
            body: None,
            pinned: None,
            deadline: None,
        }
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<Request, Failure> {
        let key = self.held.key().map_err(|_| {
            self.endpoint
                .refused_itself("this adapter holds no key for Seerr")
        })?;
        let mut headers = vec![(KEY_HEADER.to_owned(), key)];
        if body.is_some() {
            headers.push((CONTENT_TYPE.to_owned(), JSON.to_owned()));
        }
        Ok(Request {
            method,
            url: self.endpoint.url(&format!("{API}{path}")),
            headers,
            body,
            pinned: None,
            deadline: None,
        })
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<Response, Failure> {
        self.mending().await;
        self.endpoint.send(&self.request(method, path, body)?).await
    }

    /// A move cut off put right before anything else is asked. A call goes on where that did
    /// not come through: Seerr signs nobody in meanwhile, and the next call tries again.
    fn mending(&self) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            if self.mends {
                let _ = self.mended().await;
            }
        })
    }

    async fn send_as(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
        member: u64,
    ) -> Result<Response, Failure> {
        self.mending().await;
        let mut request = self.request(method, path, body)?;
        request
            .headers
            .push((ACTING_AS.to_owned(), member.to_string()));
        self.endpoint.send(&request).await
    }

    /// Whether Seerr serves Plex.
    async fn serves_plex(&self) -> Result<bool, Failure> {
        Ok(self.public_settings().await?.media_server_type == Some(plex::PLEX_SERVER_TYPE))
    }

    async fn public_settings(&self) -> Result<PublicSettings, Failure> {
        let response = self.send(Method::Get, PUBLIC, None).await?;
        self.endpoint
            .decode(&response, "the public settings could not be read")
    }

    async fn held_server(&self) -> Result<HeldServer, Failure> {
        let response = self.send(Method::Get, HELD_SERVER, None).await?;
        self.endpoint
            .decode(&response, "the media server Seerr holds could not be read")
    }

    async fn holds(&self, server: &Reached<'_>) -> Result<bool, Failure> {
        Ok(self.held_server().await?.is(server))
    }

    fn reached<'a>(&self, server_url: &'a str) -> Result<Reached<'a>, Failure> {
        taken_apart(server_url).ok_or_else(|| self.endpoint.refused_itself(NOT_AN_ADDRESS))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PublicSettings {
    #[serde(default)]
    initialized: bool,
    #[serde(default)]
    media_server_type: Option<u8>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeldServer {
    ip: String,
    port: u16,
    #[serde(default)]
    use_ssl: Option<bool>,
    #[serde(default)]
    url_base: Option<String>,
}

impl HeldServer {
    fn is(&self, server: &Reached<'_>) -> bool {
        self.ip == server.host
            && self.port == server.port
            && self.use_ssl.unwrap_or(false) == server.secure
            && self.url_base.as_deref().unwrap_or("") == server.base
    }
}

#[derive(Deserialize)]
struct WebPush {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    types: u32,
}

#[async_trait]
impl Requests for Seerr {
    async fn initialized(&self) -> Result<bool, Failure> {
        Ok(self.public_settings().await?.initialized)
    }

    async fn answers(&self) -> Result<(), Failure> {
        let response = self.send(Method::Get, OWN_ACCOUNT, None).await?;
        self.endpoint.expect_success(&response)
    }

    async fn establish(&self, source: &IdentitySource) -> Result<(), Failure> {
        if moving::damaged(self).await {
            return moving::anew(self, source).await;
        }
        self.mended().await?;
        let answered = self.send(Method::Get, OWN_ACCOUNT, None).await?;
        match self.endpoint.expect_success(&answered) {
            Ok(()) => return moving::owner(self, source, &answered).await,
            Err(Failure::Unauthorised { .. }) => {}
            Err(failure) => return Err(failure),
        }
        match signing(source)? {
            Signing::Named { server, account } => {
                signing::first(self, server, account, &self.reached(&source.at)?).await
            }
            Signing::Keyed(..) => Err(unsupported(OWNER_FROM_A_SIGN_IN)),
            Signing::Plex(Some(token)) => plex::signed_in(self, token).await,
            Signing::Plex(None) => Err(self.endpoint.refused_itself(plex::OWNER_SIGNS_IN)),
        }
    }

    async fn owner_due(&self, source: &IdentitySource) -> Result<bool, Failure> {
        let Some(server) = signing::server(source)? else {
            return Ok(false);
        };
        if moving::damaged(self).await {
            return Ok(true);
        }
        self.mended().await?;
        let answered = self.send(Method::Get, OWN_ACCOUNT, None).await?;
        match self.endpoint.expect_success(&answered) {
            Ok(()) => {}
            Err(Failure::Unauthorised { .. }) => return Ok(true),
            Err(failure) => return Err(failure),
        }
        match moving::due(self, source, server, &answered).await? {
            Due::SignIn => Ok(true),
            Due::Nothing | Due::Number | Due::Refused(_) => Ok(false),
            Due::Untold(failure) => Err(failure),
        }
    }

    async fn owned(&self) -> Result<bool, Failure> {
        signing::owned(self).await
    }

    async fn configure_identity(&self, source: &IdentitySource) -> Result<(), Failure> {
        self.mended().await?;
        let signing = signing(source)?;
        let route = self.reached(&source.at)?;
        match signing {
            Signing::Named { .. } => return Err(unsupported(FINISHED_WITH_A_KEY)),
            Signing::Keyed(server, key) => {
                match self.public_settings().await?.media_server_type {
                    Some(held) if held == server.number() && self.holds(&route).await? => {}
                    Some(NO_MEDIA_SERVER) => return Err(self.endpoint.refused_itself(UNSIGNED)),
                    _ => return Err(self.endpoint.refused_itself(HELD_ELSEWHERE)),
                }
                linking::keyed(self, &route, key).await?;
                offered(self, source.members_sign_in).await?;
            }
            Signing::Plex(token) => {
                let held = self.public_settings().await?.media_server_type;
                plex::configured(self, token, &route, held, source.members_sign_in).await?;
            }
        }
        let finished = self
            .send(Method::Post, "/settings/initialize", None)
            .await?;
        self.endpoint.expect_success(&finished)
    }

    async fn requests(&self) -> Result<Vec<HouseholdRequest>, Failure> {
        let mut requests = Vec::new();
        let mut skip = 0;
        loop {
            let path =
                format!("/request?take={REQUEST_PAGE}&skip={skip}&sort=added&sortDirection=desc");
            let response = self.send(Method::Get, &path, None).await?;
            let page: RequestPage = self
                .endpoint
                .decode(&response, "the household's requests could not be read")?;
            let on_this_page = page.results.len();
            requests.extend(page.results.into_iter().map(RequestRecord::into_request));
            if on_this_page < REQUEST_PAGE || requests.len() >= page.page_info.results {
                break;
            }
            skip += REQUEST_PAGE;
        }
        Ok(requests)
    }

    async fn fulfilment_targets(&self) -> Result<Vec<RegisteredTarget>, Failure> {
        targets::fulfilment_targets(self).await
    }

    async fn add_fulfilment_target(&self, target: &FulfilmentTarget) -> Result<(), Failure> {
        targets::add_fulfilment_target(self, target).await
    }

    async fn move_fulfilment_target(
        &self,
        held: &RegisteredTarget,
        at: &lemonfiber_ports::service::Endpoint,
        key: &str,
    ) -> Result<(), Failure> {
        targets::move_fulfilment_target(self, held, at, key).await
    }

    async fn fulfilment_target_filing(
        &self,
        held: &RegisteredTarget,
    ) -> Result<TargetFiling, Failure> {
        targets::fulfilment_target_filing(self, held).await
    }

    async fn refile_fulfilment_target(
        &self,
        held: &RegisteredTarget,
        filing: &TargetFiling,
    ) -> Result<(), Failure> {
        targets::refile_fulfilment_target(self, held, filing).await
    }

    async fn test_fulfilment_target(
        &self,
        kind: Kind,
        at: &lemonfiber_ports::service::Endpoint,
        key: &str,
    ) -> Result<(), Failure> {
        targets::test_fulfilment_target(self, kind, at, key).await
    }

    async fn media_server_link(&self) -> Result<MediaServerLink, Failure> {
        if self.serves_plex().await? {
            return plex::link(self).await;
        }
        linking::media_server_link(self).await
    }

    async fn link_media_server(
        &self,
        at: &lemonfiber_ports::service::Endpoint,
        key: &str,
    ) -> Result<(), Failure> {
        self.held_to_an_address(at)?;
        if self.serves_plex().await? {
            return plex::linked(self, at, key).await;
        }
        linking::link_media_server(self, at, key).await
    }

    async fn minted_as(&self) -> Result<String, Failure> {
        Ok(MINTED_AS.to_owned())
    }

    async fn end_sessions(&self) -> Result<(), Failure> {
        sessions::ended(self, &self.shared).await
    }

    async fn follow_arrivals(
        &self,
        ours: &[RegisteredTarget],
        heard: &[String],
    ) -> Result<Arrivals, Failure> {
        arriving::followed(self, ours, heard).await
    }

    async fn link_members(&self, members: &[String]) -> Result<(), Failure> {
        if members.is_empty() {
            return Ok(());
        }
        if self.serves_plex().await? {
            return plex::members_linked(self, members).await;
        }
        carrying::linked(self, members).await
    }

    async fn member_for(&self, media_server_id: &str) -> Result<Option<String>, Failure> {
        Ok(self
            .member(
                media_server_id,
                "the account Seerr holds for them could not be read",
            )
            .await?
            .map(|held| held.id.to_string()))
    }

    async fn requesting(&self, media_server_id: &str) -> Result<Option<Requesting>, Failure> {
        Ok(self
            .member(
                media_server_id,
                "what this member may ask for could not be read",
            )
            .await?
            .map(|held| Requesting {
                id: held.id.to_string(),
                approves_own: approves_own(held.permissions),
            }))
    }

    async fn approval_first(&self, id: &str) -> Result<(), Failure> {
        lemonfiber_ports::service::Approving::approves_own(self, id, false).await
    }

    async fn remove_member(&self, id: &str) -> Result<(), Failure> {
        let gone = self
            .send(Method::Delete, &self.member_path(id)?, None)
            .await?;
        self.endpoint.expect_success(&gone)
    }

    async fn telling(&self) -> Result<Telling, Failure> {
        let response = self.send(Method::Get, WEBPUSH, None).await?;
        let held: WebPush = self
            .endpoint
            .decode(&response, "what the household is told could not be read")?;
        Ok(telling(held.enabled, held.types))
    }

    async fn tell(&self, telling: &Telling) -> Result<(), Failure> {
        let body = serde_json::json!({
            "enabled": telling.enabled,
            "types": bits(&telling.occasions),
        })
        .to_string();
        let written = self.send(Method::Post, WEBPUSH, Some(body)).await?;
        self.endpoint.expect_success(&written)
    }
}

impl Seerr {
    fn held_to_an_address(&self, at: &lemonfiber_ports::service::Endpoint) -> Result<(), Failure> {
        if an_address(&at.host, at.port, &at.base) {
            Ok(())
        } else {
            Err(self.endpoint.refused_itself(NOT_AN_ADDRESS))
        }
    }

    fn member_path(&self, id: &str) -> Result<String, Failure> {
        if (1..=LONGEST_NUMBER).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit())
        {
            Ok(format!("{MEMBERS}/{id}"))
        } else {
            Err(self
                .endpoint
                .refused_itself("that is not an account Seerr numbers"))
        }
    }

    async fn member(
        &self,
        media_server_id: &str,
        whenever: &str,
    ) -> Result<Option<MemberResource>, Failure> {
        if plex::a_plex_id(media_server_id) {
            return plex::member(self, media_server_id, whenever).await;
        }
        if !an_identity(media_server_id) {
            return Err(self
                .endpoint
                .refused_itself("that is not an account the identity source names"));
        }
        let response = self
            .send(
                Method::Get,
                &format!("{MEMBERS}/jellyfin/{media_server_id}"),
                None,
            )
            .await?;
        if response.status == NOT_FOUND {
            return Ok(None);
        }
        self.endpoint.decode(&response, whenever).map(Some)
    }
}

fn an_identity(id: &str) -> bool {
    let digits = id.bytes().filter(|byte| *byte != b'-').count();
    digits == IDENTITY_DIGITS
        && id.len() <= IDENTITY_DIGITS + IDENTITY_DASHES
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
}

/// Something Seerr is not asked to do, for `detail`.
pub(super) fn unsupported(detail: &'static str) -> Failure {
    Failure::Unsupported {
        service: SERVICE.to_owned(),
        detail: own(detail),
        behind: None,
    }
}

/// Why a file the adapter keeps was not written or read, naming neither the file nor what is
/// in it.
pub(super) const fn cause(why: &Unshared) -> &'static str {
    match why {
        Unshared::Named(_) => "its name is not one plain file name",
        Unshared::Linked(_) => "it is a link or not a plain file, in the adapter's own directory",
        Unshared::Large(_) => "it is larger than the adapter reads",
        Unshared::Failed(..) => {
            "the system refused it: see whether the disk is full and whose the adapter's own \
             directory is"
        }
    }
}

/// Said of a file the adapter keeps where nothing more is known of it.
const NOT_REACHED: &str = "the system refused it, or it is not in the shape the adapter writes";

/// Why a file the adapter keeps was not written, read or taken away, naming nothing in it.
pub(super) fn reason(why: &(dyn std::error::Error + Send + Sync + 'static)) -> &'static str {
    why.downcast_ref::<Unshared>().map_or(NOT_REACHED, cause)
}

#[cfg(test)]
mod tests;
