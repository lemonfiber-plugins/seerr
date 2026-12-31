//! How Seerr reaches hosts outside the machine: the proxy and the hosts it reaches without
//! it, held in its network settings; the fetches of its own it holds a switch for, on by
//! whether the proxy carries it to their host; and the hosts the proxy carries it to, kept beside the
//! adapter, since Seerr holds no record of them.

use std::collections::BTreeSet;
use std::path::Path;

use async_trait::async_trait;
use lemonfiber_adapter_kit::shared::{Shared, SharedName};
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Failure, RouteOut, RoutingOut};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{a_host, reason, taken_apart, Seerr, MAIN_SETTINGS};

/// Where Seerr's network settings, its proxy among them, are read and written.
const NETWORK: &str = "/settings/network";

/// Where Seerr's metadata providers for television and anime are read and written.
const METADATA: &str = "/settings/metadatas";

/// The file the adapter keeps the hosts the proxy carries Seerr to in.
const KEPT: &str = "route-out.json";

/// The mode the kept file is written with: the owner's read and write alone.
const OWNER_ONLY: u32 = 0o600;

/// The host Seerr's artwork cache fetches from.
const ARTWORK: &str = "image.tmdb.org";

/// The host Seerr asks which release is the newest.
const RELEASES: &str = "api.github.com";

/// The host Seerr asks for TVDB's metadata.
const TVDB_API: &str = "api4.thetvdb.com";

/// Seerr's name for TVDB as a metadata provider.
const TVDB: &str = "tvdb";

/// Seerr's name for TMDB as a metadata provider.
const TMDB: &str = "tmdb";

/// The scheme a proxy Seerr is handed is reached in.
const PLAIN: &str = "http://";

/// The scheme a proxy Seerr reaches over TLS is named with.
const SECURE: &str = "https://";

const NOT_A_PROXY: &str = "the proxy is not an address of the form http://<host>:<port>";

const UNKEPT: &str = "the hosts the proxy carries Seerr to could not be kept or read";

const NOT_A_HOST: &str = "a host the route names is not one Seerr can be told";

/// Seerr's network settings, as far as its proxy goes.
#[derive(Deserialize)]
struct Network {
    proxy: Proxy,
}

/// The proxy Seerr reaches hosts outside the machine through.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Proxy {
    enabled: bool,
    hostname: String,
    port: u16,
    use_ssl: bool,
    bypass_filter: String,
}

/// Seerr's main settings, as far as its artwork cache and its look for a newer release go.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Main {
    cache_images: bool,
    version_check: bool,
}

/// The metadata providers Seerr reads television and anime from.
#[derive(Deserialize)]
struct Metadata {
    tv: String,
    anime: String,
}

/// What the adapter keeps of the route it was last handed: the hosts the proxy carries
/// Seerr to, and nothing else.
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    carried: BTreeSet<String>,
}

#[async_trait]
impl RoutingOut for Seerr {
    async fn route_out(&self) -> Result<RouteOut, Failure> {
        let network: Network = read(self, NETWORK, "the network settings").await?;
        let proxy = network.proxy;
        let direct = bypassed(&proxy.bypass_filter);
        if !proxy.enabled {
            return Ok(RouteOut {
                proxy: None,
                carried: BTreeSet::new(),
                direct,
            });
        }
        let main: Main = read(self, MAIN_SETTINGS, "the main settings").await?;
        let metadata: Metadata = read(self, METADATA, "the metadata providers").await?;
        let mut carried = kept(self).await?.carried;
        switched(&mut carried, ARTWORK, Some(main.cache_images));
        switched(&mut carried, RELEASES, Some(main.version_check));
        switched(&mut carried, TVDB_API, from_tvdb(&metadata));
        let scheme = if proxy.use_ssl { SECURE } else { PLAIN };
        Ok(RouteOut {
            proxy: Some(format!("{scheme}{}:{}", proxy.hostname, proxy.port)),
            carried,
            direct,
        })
    }

    async fn set_route_out(&self, route: &RouteOut) -> Result<(), Failure> {
        if !route
            .direct
            .iter()
            .chain(&route.carried)
            .all(|host| a_host(host))
        {
            return Err(self.endpoint.refused_itself(NOT_A_HOST));
        }
        let proxy = match &route.proxy {
            Some(proxy) => {
                Some(proxied(proxy).ok_or_else(|| self.endpoint.refused_itself(NOT_A_PROXY))?)
            }
            None => None,
        };
        let carried = if proxy.is_some() {
            route.carried.clone()
        } else {
            BTreeSet::new()
        };
        let bypass = route
            .direct
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(",");
        let network = match proxy {
            Some((hostname, port)) => json!({"proxy": {
                "enabled": true, "hostname": hostname, "port": port, "useSsl": false,
                "user": "", "password": "", "bypassFilter": bypass, "bypassLocalAddresses": false
            }}),
            None => json!({"proxy": {
                "enabled": false, "bypassFilter": bypass, "bypassLocalAddresses": false
            }}),
        };
        written(self, Method::Post, NETWORK, &network).await?;
        let fetched = json!({
            "cacheImages": carried.contains(ARTWORK),
            "versionCheck": carried.contains(RELEASES)
        });
        written(self, Method::Post, MAIN_SETTINGS, &fetched).await?;
        let wanted = if carried.contains(TVDB_API) {
            TVDB
        } else {
            TMDB
        };
        let metadata: Metadata = read(self, METADATA, "the metadata providers").await?;
        if metadata.tv != wanted || metadata.anime != wanted {
            let providers = json!({"tv": wanted, "anime": wanted});
            written(self, Method::Put, METADATA, &providers).await?;
        }
        keep(self, &Kept { carried }).await
    }
}

/// What Seerr answers at `path`, read as `T`; `what` names it where it does not parse.
async fn read<T: DeserializeOwned>(seerr: &Seerr, path: &str, what: &str) -> Result<T, Failure> {
    let response = seerr.send(Method::Get, path, None).await?;
    seerr
        .endpoint
        .decode(&response, &format!("{what} could not be read"))
}

/// `body` written to Seerr at `path` with `method`, refused unless Seerr takes it.
async fn written(seerr: &Seerr, method: Method, path: &str, body: &Value) -> Result<(), Failure> {
    let response = seerr.send(method, path, Some(body.to_string())).await?;
    seerr.endpoint.expect_success(&response)
}

/// The hosts Seerr reaches without its proxy, as its bypass filter lists them.
fn bypassed(filter: &str) -> BTreeSet<String> {
    filter
        .split(',')
        .map(str::trim)
        .filter(|host| !host.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `carried` with `host` where Seerr fetches from it and without it where it does not;
/// where Seerr is of two minds, the opposite of what was kept, so the route is written
/// again.
fn switched(carried: &mut BTreeSet<String>, host: &str, fetching: Option<bool>) {
    match fetching {
        Some(true) => {
            carried.insert(host.to_owned());
        }
        Some(false) => {
            carried.remove(host);
        }
        None => {
            if !carried.remove(host) {
                carried.insert(host.to_owned());
            }
        }
    }
}

/// Whether Seerr reads television and anime from TVDB: yes where both are, no where
/// neither is, and none where only one is.
fn from_tvdb(metadata: &Metadata) -> Option<bool> {
    match (metadata.tv.as_str(), metadata.anime.as_str()) {
        (TVDB, TVDB) => Some(true),
        (TMDB, TMDB) => Some(false),
        _ => None,
    }
}

/// The host and port of `proxy`, where it is exactly `http://<host>:<port>`.
fn proxied(proxy: &str) -> Option<(&str, u16)> {
    let reached = taken_apart(proxy)?;
    (!reached.secure
        && reached.base.is_empty()
        && proxy == format!("{PLAIN}{}:{}", reached.host, reached.port))
    .then_some((reached.host, reached.port))
}

/// Why the route kept beside the adapter could not be read or written.
type Unkept = Box<dyn std::error::Error + Send + Sync>;

/// What the adapter keeps of the route it was last handed, or nothing kept yet.
async fn kept(seerr: &Seerr) -> Result<Kept, Failure> {
    held(&seerr.kept)
        .await
        .map_err(|why| unkept(seerr, why.as_ref()))
}

/// `kept` written as what the adapter keeps of the route, readable by its owner alone.
async fn keep(seerr: &Seerr, kept: &Kept) -> Result<(), Failure> {
    holding(&seerr.kept, kept)
        .await
        .map_err(|why| unkept(seerr, why.as_ref()))
}

/// What `directory` holds of the route, or nothing kept yet.
async fn held(directory: &Path) -> Result<Kept, Unkept> {
    let name = SharedName::new(KEPT)?;
    let Some(contents) = Shared::at(directory).read(&name).await? else {
        return Ok(Kept::default());
    };
    Ok(serde_json::from_slice(&contents)?)
}

/// `kept` written into `directory`, readable by its owner alone.
async fn holding(directory: &Path, kept: &Kept) -> Result<(), Unkept> {
    let name = SharedName::new(KEPT)?;
    let contents = serde_json::to_vec(kept)?;
    Ok(Shared::at(directory)
        .write(&name, contents, OWNER_ONLY)
        .await?)
}

/// The refusal for the hosts the proxy carries Seerr to, kept or read, failing for `why`.
fn unkept(seerr: &Seerr, why: &(dyn std::error::Error + Send + Sync + 'static)) -> Failure {
    seerr
        .endpoint
        .refused_in_parts(&[UNKEPT, ": ", reason(why)])
}

#[cfg(test)]
mod tests;
