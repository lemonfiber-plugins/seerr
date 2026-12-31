//! Seerr learning what the media server holds: the libraries of films and series it has not
//! seen there before switched on, the targets it is given scanned, and one look through whole
//! libraries as they are switched on.
//!
//! Seerr knows whether a library is on and not whether somebody switched it off, so the
//! adapter keeps which libraries it has seen, for each media server by the identity that
//! server gives itself. One Seerr lists no more is forgotten, since Seerr forgets with it
//! whether it was on.

use std::collections::{BTreeMap, BTreeSet};

use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Arrivals, Failure, LeftOff, RegisteredTarget};
use serde::{Deserialize, Serialize};

use super::members::NOT_FOUND;
use super::{cause, moving, plex, targets, Seerr, HELD_SERVER, NO_MEDIA_SERVER, OWNER_ONLY};

/// The file the adapter keeps which libraries it has seen in.
const SEEN: &str = "seen-libraries.json";

/// What Seerr calls a library of films and one of series.
const FOLLOWED: [&str; 2] = ["movie", "show"];

const SWITCHED_OFF: &str = "it is off in Seerr, and lemonfiber switches on only a library it has \
     not seen there before. Switch it on in Seerr's settings to have Seerr look in it";

const FORGOTTEN: &str = "it is off in Seerr, and lemonfiber lost which libraries it has seen, so \
     somebody may have switched it off on purpose. Switch it on in Seerr's settings to have \
     Seerr look in it";

const THE_REST: &str = "the rest of the libraries";

const NOWHERE: &str = "Seerr reaches no media server it names, so it has no library to look in";

const NOT_KEPT: &str = "which libraries lemonfiber has seen in Seerr could not be kept or read";

/// The media server Seerr reaches, as Seerr's settings and jobs name it.
struct Server {
    /// Where its settings are.
    settings: &'static str,
    /// The job that looks through its whole libraries.
    whole: &'static str,
}

const PLEX: Server = Server {
    settings: "/settings/plex",
    whole: "plex-full-scan",
};

const JELLYFIN_OR_EMBY: Server = Server {
    settings: HELD_SERVER,
    whole: "jellyfin-full-scan",
};

/// Who a media server says it is, as Seerr keeps it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Named {
    #[serde(default, alias = "machineId")]
    server_id: String,
}

/// A library as Seerr lists it.
#[derive(Deserialize)]
struct Library {
    id: String,
    name: String,
    enabled: bool,
    #[serde(rename = "type")]
    kind: String,
}

/// What the adapter keeps of one media server.
#[derive(Clone, Default, Deserialize, Serialize)]
struct Seen {
    /// The libraries it has seen there.
    libraries: BTreeSet<String>,
    /// Whether Seerr is still to look through whole libraries once.
    owed: bool,
}

/// What the adapter keeps of every media server, by the identity each gives itself.
type Kept = BTreeMap<String, Seen>;

/// Seerr following what arrives in the media server's libraries and at `ours`, with what is
/// `heard` of what it switched on beside them named no more. A failure is returned while
/// nothing was switched on; after that it is what stays off, so what was is still said.
pub(super) async fn followed(
    seerr: &Seerr,
    ours: &[RegisteredTarget],
    heard: &[String],
) -> Result<Arrivals, Failure> {
    moving::told(seerr, heard).await?;
    let mut arrivals = Arrivals::default();
    if let Err(failure) = switched_on(seerr, ours, &mut arrivals).await {
        if arrivals.on.is_empty() {
            return Err(failure);
        }
        arrivals.left.push(LeftOff {
            name: THE_REST.to_owned(),
            why: failure.to_string(),
        });
    }
    arrivals.besides = moving::untold(seerr);
    Ok(arrivals)
}

/// Each of `ours` scanned and each library not seen before looked in, `arrivals` saying each
/// as it is done.
async fn switched_on(
    seerr: &Seerr,
    ours: &[RegisteredTarget],
    arrivals: &mut Arrivals,
) -> Result<(), Failure> {
    for target in ours {
        arrivals.on.extend(targets::scanned(seerr, target).await?);
    }
    let server = server(seerr).await?;
    let identity = identity(seerr, &server).await?;
    let before = ids(&listed(seerr, &server, Method::Get, "").await?);
    let held = kept(seerr).await?;
    let lost = held.is_none() && !before.is_empty();
    let mut kept = held.unwrap_or_default();
    let mut seen = kept.remove(&identity).unwrap_or_default();
    if lost {
        seen.libraries = before;
    } else {
        seen.libraries.retain(|id| before.contains(id));
    }
    keep(seerr, &mut kept, &identity, &seen).await?;

    let libraries = listed(seerr, &server, Method::Post, "/sync").await?;
    let (known, fresh): (Vec<&Library>, Vec<&Library>) = libraries
        .iter()
        .filter(|one| FOLLOWED.contains(&one.kind.as_str()))
        .partition(|one| seen.libraries.contains(&one.id));
    let why = if lost { FORGOTTEN } else { SWITCHED_OFF };
    arrivals
        .left
        .extend(known.iter().filter(|one| !one.enabled).map(|one| LeftOff {
            name: one.name.clone(),
            why: why.to_owned(),
        }));
    if !fresh.is_empty() {
        seen.owed = true;
        keep(seerr, &mut kept, &identity, &seen).await?;
    }
    for library in &fresh {
        if !library.enabled {
            enabled(seerr, &server, library).await?;
            arrivals.on.push(library.name.clone());
        }
        seen.libraries.insert(library.id.clone());
    }
    if seen.owed {
        looked_through(seerr, &server).await?;
        seen.owed = false;
    }
    keep(seerr, &mut kept, &identity, &seen).await
}

/// The media server Seerr reaches.
async fn server(seerr: &Seerr) -> Result<Server, Failure> {
    match seerr.public_settings().await?.media_server_type {
        Some(plex::PLEX_SERVER_TYPE) => Ok(PLEX),
        Some(NO_MEDIA_SERVER) | None => Err(seerr.endpoint.refused_itself(NOWHERE)),
        Some(_) => Ok(JELLYFIN_OR_EMBY),
    }
}

/// Who `server` says it is.
async fn identity(seerr: &Seerr, server: &Server) -> Result<String, Failure> {
    let response = seerr.send(Method::Get, server.settings, None).await?;
    let named: Named = seerr
        .endpoint
        .decode(&response, "the media server Seerr holds could not be read")?;
    if named.server_id.is_empty() {
        return Err(seerr.endpoint.refused_itself(NOWHERE));
    }
    Ok(named.server_id)
}

/// The libraries Seerr lists at `server`, asked by `method` at `path` beneath them: none where
/// the media server holds none.
async fn listed(
    seerr: &Seerr,
    server: &Server,
    method: Method,
    path: &str,
) -> Result<Vec<Library>, Failure> {
    let at = format!("{}/library{path}", server.settings);
    let response = seerr.send(method, &at, None).await?;
    if response.status == NOT_FOUND {
        return Ok(Vec::new());
    }
    seerr.endpoint.decode(
        &response,
        "the libraries Seerr finds at the media server could not be read",
    )
}

/// The id of each of `libraries`.
fn ids(libraries: &[Library]) -> BTreeSet<String> {
    libraries.iter().map(|one| one.id.clone()).collect()
}

/// Seerr looking in `library` at `server`.
async fn enabled(seerr: &Seerr, server: &Server, library: &Library) -> Result<(), Failure> {
    let id = &library.id;
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
    if id.is_empty() || !id.bytes().all(plain) {
        return Err(seerr
            .endpoint
            .refused_itself("Seerr lists a library under an id no media server gives one"));
    }
    let at = format!("{}/library/{id}", server.settings);
    let body = serde_json::json!({ "enabled": true }).to_string();
    let written = seerr.send(Method::Put, &at, Some(body)).await?;
    seerr.endpoint.expect_success(&written)
}

/// Seerr started on a look through every library it looks in at `server`, whole.
async fn looked_through(seerr: &Seerr, server: &Server) -> Result<(), Failure> {
    let at = format!("/settings/jobs/{}/run", server.whole);
    let started = seerr.send(Method::Post, &at, None).await?;
    seerr.endpoint.expect_success(&started)
}

/// What the adapter keeps of the libraries it has seen: nothing where it keeps none, or what
/// it keeps cannot be made out.
async fn kept(seerr: &Seerr) -> Result<Option<Kept>, Failure> {
    let held = read(seerr).await.map_err(|why| unkept(seerr, &why))?;
    Ok(held.and_then(|held| serde_json::from_slice(&held).ok()))
}

async fn read(seerr: &Seerr) -> Result<Option<Vec<u8>>, Unshared> {
    Shared::at(&seerr.kept).read(&SharedName::new(SEEN)?).await
}

/// `kept` written in place of what the adapter kept before, `seen` at `identity` in it.
async fn keep(seerr: &Seerr, kept: &mut Kept, identity: &str, seen: &Seen) -> Result<(), Failure> {
    kept.insert(identity.to_owned(), seen.clone());
    let contents = serde_json::to_vec(kept).unwrap_or_default();
    written(seerr, contents)
        .await
        .map_err(|why| unkept(seerr, &why))
}

async fn written(seerr: &Seerr, contents: Vec<u8>) -> Result<(), Unshared> {
    let name = SharedName::new(SEEN)?;
    Shared::at(&seerr.kept)
        .write(&name, contents, OWNER_ONLY)
        .await
}

fn unkept(seerr: &Seerr, why: &Unshared) -> Failure {
    seerr
        .endpoint
        .refused_in_parts(&[NOT_KEPT, ": ", cause(why)])
}

#[cfg(test)]
mod tests;
