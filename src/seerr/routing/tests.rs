use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_fixtures::scratch::Scratch;
use lemonfiber_fixtures::support::FixedRandom;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Failure, RouteOut, RoutingOut};
use serde_json::{json, Value};

use super::{Seerr, KEPT};

const BASE: &str = "http://seerr:5055";

const KEY: &str = "owner-key";

const PROXY: &str = "http://seerr-egress:3128";

fn scratch() -> Scratch {
    static TAKEN: AtomicUsize = AtomicUsize::new(0);
    Scratch::new(&format!(
        "seerr-route-{}",
        TAKEN.fetch_add(1, Ordering::Relaxed)
    ))
}

fn seerr_keeping(answers: Vec<Answer>, kept: &Scratch) -> (Seerr, Arc<Fake>) {
    let http = Fake::in_turn(answers);
    let seerr = Seerr::new(
        http.clone(),
        BASE,
        Arc::new(KEY.to_owned()),
        kept.path(),
        kept.path(),
        Arc::new(FixedRandom(None)),
    );
    (seerr, http)
}

fn hosts(named: &[&str]) -> BTreeSet<String> {
    named.iter().map(|host| (*host).to_owned()).collect()
}

fn network(enabled: bool, filter: &str) -> Answer {
    Answer::reply(
        200,
        json!({"csrfProtection": false, "proxy": {
            "enabled": enabled, "hostname": "seerr-egress", "port": 3128, "useSsl": false,
            "user": "", "password": "", "bypassFilter": filter, "bypassLocalAddresses": false
        }})
        .to_string(),
    )
}

fn main_settings(cached: bool) -> Answer {
    fetching(cached, false)
}

/// Seerr's main settings with its artwork cache on where `cached`, and its look for a newer
/// release on where `checking`.
fn fetching(cached: bool, checking: bool) -> Answer {
    let settings = json!({"cacheImages": cached, "versionCheck": checking, "apiKey": KEY});
    Answer::reply(200, settings.to_string())
}

fn metadata(tv: &str, anime: &str) -> Answer {
    Answer::reply(200, json!({"tv": tv, "anime": anime}).to_string())
}

fn taken() -> Answer {
    Answer::reply(200, "{}")
}

fn kept_route(kept: &Scratch) -> Option<Value> {
    let contents = std::fs::read(kept.path().join(KEPT)).ok()?;
    serde_json::from_slice(&contents).ok()
}

fn keep(kept: &Scratch, carried: &[&str]) {
    let written = std::fs::write(
        kept.path().join(KEPT),
        json!({ "carried": carried }).to_string(),
    );
    assert!(written.is_ok(), "{written:?}");
}

fn asked(http: &Fake) -> Vec<(Method, String, Option<Value>)> {
    http.requests()
        .into_iter()
        .map(|one| {
            (
                one.method,
                one.url.trim_start_matches(BASE).to_owned(),
                one.body.and_then(|body| serde_json::from_str(&body).ok()),
            )
        })
        .collect()
}

fn wanted(carried: &[&str]) -> RouteOut {
    RouteOut {
        proxy: Some(PROXY.to_owned()),
        carried: hosts(carried),
        direct: hosts(&["requests", "sonarr"]),
    }
}

#[tokio::test]
async fn a_seerr_with_no_proxy_is_carried_nowhere_and_reaches_its_bypassed_hosts() {
    let kept = scratch();
    keep(&kept, &["api.themoviedb.org"]);
    let (seerr, http) = seerr_keeping(vec![network(false, "requests, sonarr,,")], &kept);

    let route = seerr.route_out().await;

    assert_eq!(
        route.ok(),
        Some(RouteOut {
            proxy: None,
            carried: BTreeSet::new(),
            direct: hosts(&["requests", "sonarr"]),
        })
    );
    assert_eq!(http.requests().len(), 1);
}

#[tokio::test]
async fn the_hosts_carried_are_those_kept_save_the_ones_seerr_switches_itself() {
    let kept = scratch();
    keep(
        &kept,
        &[
            "api.themoviedb.org",
            "plex.tv",
            "image.tmdb.org",
            "api4.thetvdb.com",
        ],
    );
    let (seerr, _) = seerr_keeping(
        vec![
            network(true, "requests,sonarr"),
            main_settings(false),
            metadata("tmdb", "tmdb"),
        ],
        &kept,
    );
    assert_eq!(
        seerr.route_out().await.ok(),
        Some(wanted(&["api.themoviedb.org", "plex.tv"]))
    );

    let kept = scratch();
    keep(&kept, &["api.themoviedb.org"]);
    let (seerr, _) = seerr_keeping(
        vec![
            network(true, "requests,sonarr"),
            main_settings(true),
            metadata("tvdb", "tvdb"),
        ],
        &kept,
    );
    assert_eq!(
        seerr.route_out().await.ok(),
        Some(wanted(&[
            "api.themoviedb.org",
            "api4.thetvdb.com",
            "image.tmdb.org"
        ]))
    );
}

#[tokio::test]
async fn metadata_read_from_two_providers_is_answered_as_differing_from_what_was_kept() {
    for (carried, answered) in [
        (
            vec!["api.themoviedb.org"],
            vec!["api.themoviedb.org", "api4.thetvdb.com"],
        ),
        (
            vec!["api.themoviedb.org", "api4.thetvdb.com"],
            vec!["api.themoviedb.org"],
        ),
    ] {
        let kept = scratch();
        keep(&kept, &carried);
        let (seerr, _) = seerr_keeping(
            vec![
                network(true, "requests,sonarr"),
                main_settings(false),
                metadata("tvdb", "tmdb"),
            ],
            &kept,
        );
        assert_eq!(
            seerr.route_out().await.ok(),
            Some(wanted(&answered)),
            "{carried:?}"
        );
    }
}

#[tokio::test]
async fn nothing_kept_yet_is_nothing_carried_beyond_what_seerr_switches() {
    let kept = scratch();
    let (seerr, _) = seerr_keeping(
        vec![
            network(true, "requests,sonarr"),
            main_settings(true),
            metadata("tmdb", "tmdb"),
        ],
        &kept,
    );
    assert_eq!(
        seerr.route_out().await.ok(),
        Some(wanted(&["image.tmdb.org"]))
    );
}

#[tokio::test]
async fn a_route_is_written_into_seerr_and_kept_and_read_back_as_it_was_handed() {
    let kept = scratch();
    let route = wanted(&[
        "api.themoviedb.org",
        "api4.thetvdb.com",
        "image.tmdb.org",
        "plex.tv",
    ]);
    let (seerr, http) = seerr_keeping(
        vec![taken(), taken(), metadata("tmdb", "tmdb"), taken()],
        &kept,
    );

    assert!(seerr.set_route_out(&route).await.is_ok());

    assert_eq!(
        asked(&http),
        [
            (
                Method::Post,
                "/api/v1/settings/network".to_owned(),
                Some(json!({"proxy": {
                    "enabled": true, "hostname": "seerr-egress", "port": 3128, "useSsl": false,
                    "user": "", "password": "", "bypassFilter": "requests,sonarr",
                    "bypassLocalAddresses": false
                }}))
            ),
            (
                Method::Post,
                "/api/v1/settings/main".to_owned(),
                Some(json!({"cacheImages": true, "versionCheck": false}))
            ),
            (Method::Get, "/api/v1/settings/metadatas".to_owned(), None),
            (
                Method::Put,
                "/api/v1/settings/metadatas".to_owned(),
                Some(json!({"tv": "tvdb", "anime": "tvdb"}))
            ),
        ]
    );
    let (reader, _) = seerr_keeping(
        vec![
            network(true, "requests,sonarr"),
            main_settings(true),
            metadata("tvdb", "tvdb"),
        ],
        &kept,
    );
    assert_eq!(reader.route_out().await.ok(), Some(route));
}

/// Seerr's look for a newer release switched on in Seerr since is answered as a host the proxy
/// carries it to, so the route handed again switches it off; and it is on where the route
/// carries it there.
#[tokio::test]
async fn the_look_for_a_newer_release_is_on_only_where_the_route_carries_it() {
    let kept = scratch();
    keep(&kept, &["api.themoviedb.org"]);
    let since = vec![
        network(true, "requests,sonarr"),
        fetching(false, true),
        metadata("tmdb", "tmdb"),
    ];
    let (seerr, _) = seerr_keeping(since, &kept);
    assert_eq!(
        seerr.route_out().await.ok(),
        Some(wanted(&["api.github.com", "api.themoviedb.org"]))
    );

    for (carried, on) in [("api.themoviedb.org", false), ("api.github.com", true)] {
        let kept = scratch();
        let (seerr, http) = seerr_keeping(vec![taken(), taken(), metadata("tmdb", "tmdb")], &kept);
        assert!(seerr.set_route_out(&wanted(&[carried])).await.is_ok());
        assert_eq!(
            asked(&http).get(1).and_then(|(_, _, body)| body.clone()),
            Some(json!({"cacheImages": false, "versionCheck": on})),
            "{carried}"
        );
    }
}

#[tokio::test]
async fn providers_already_as_wanted_are_not_written_again() {
    let kept = scratch();
    let (seerr, http) = seerr_keeping(vec![taken(), taken(), metadata("tmdb", "tmdb")], &kept);

    assert!(seerr
        .set_route_out(&wanted(&["api.themoviedb.org"]))
        .await
        .is_ok());

    assert_eq!(http.requests().len(), 3);
    assert_eq!(
        kept_route(&kept),
        Some(json!({"carried": ["api.themoviedb.org"]}))
    );
}

#[tokio::test]
async fn a_route_naming_no_proxy_switches_every_fetch_off_and_keeps_the_bypassed_hosts() {
    let kept = scratch();
    keep(&kept, &["api.themoviedb.org", "image.tmdb.org"]);
    let route = RouteOut {
        proxy: None,
        carried: hosts(&["image.tmdb.org"]),
        direct: hosts(&["requests"]),
    };
    let (seerr, http) = seerr_keeping(
        vec![taken(), taken(), metadata("tvdb", "tvdb"), taken()],
        &kept,
    );

    assert!(seerr.set_route_out(&route).await.is_ok());

    let sent = asked(&http);
    assert_eq!(
        sent.first().and_then(|(_, _, body)| body.clone()),
        Some(json!({"proxy": {
            "enabled": false, "bypassFilter": "requests", "bypassLocalAddresses": false
        }}))
    );
    assert_eq!(
        sent.get(1).and_then(|(_, _, body)| body.clone()),
        Some(json!({"cacheImages": false, "versionCheck": false}))
    );
    assert_eq!(
        sent.get(3).and_then(|(_, _, body)| body.clone()),
        Some(json!({"tv": "tmdb", "anime": "tmdb"}))
    );
    assert_eq!(kept_route(&kept), Some(json!({"carried": []})));
}

#[tokio::test]
async fn the_kept_file_holds_the_carried_hosts_alone_readable_by_its_owner_and_never_a_secret() {
    let kept = scratch();
    let (seerr, _) = seerr_keeping(vec![taken(), taken(), metadata("tmdb", "tmdb")], &kept);

    assert!(seerr
        .set_route_out(&wanted(&["api.themoviedb.org"]))
        .await
        .is_ok());

    let path = kept.path().join(KEPT);
    let contents = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        serde_json::from_str::<Value>(&contents).ok(),
        Some(json!({"carried": ["api.themoviedb.org"]}))
    );
    assert!(!contents.contains(KEY), "{contents}");
    assert!(!contents.contains("password"), "{contents}");
    assert_eq!(
        std::fs::metadata(&path)
            .map(|held| held.permissions().mode() & 0o777)
            .ok(),
        Some(0o600)
    );
}

#[tokio::test]
async fn a_route_seerr_cannot_be_told_is_refused_before_anything_is_asked_or_kept() {
    let malformed = [
        "https://seerr-egress:3128",
        "http://seerr-egress",
        "http://seerr-egress:3128/",
        "http://seerr-egress:3128/path",
        "http://seerr-egress:0",
        "http://seerr-egress:03128",
        "socks5://seerr-egress:1080",
        "http://user@seerr-egress:3128",
    ];
    let mut routes: Vec<RouteOut> = malformed
        .iter()
        .map(|proxy| RouteOut {
            proxy: Some((*proxy).to_owned()),
            ..wanted(&["api.themoviedb.org"])
        })
        .collect();
    for host in ["requests,evil.example", "*.example", "", "two words"] {
        routes.push(RouteOut {
            direct: hosts(&[host]),
            ..wanted(&["api.themoviedb.org"])
        });
        routes.push(wanted(&[host]));
    }
    for route in routes {
        let kept = scratch();
        let (seerr, http) = seerr_keeping(Vec::new(), &kept);
        assert!(
            matches!(
                seerr.set_route_out(&route).await,
                Err(Failure::Refused { .. })
            ),
            "{route:?}"
        );
        assert!(http.requests().is_empty(), "{route:?}");
        assert_eq!(kept_route(&kept), None, "{route:?}");
    }
}

#[tokio::test]
async fn a_write_seerr_refuses_keeps_nothing() {
    for answers in [
        vec![Answer::reply(500, "")],
        vec![taken(), Answer::reply(500, "")],
        vec![taken(), taken(), Answer::reply(500, "")],
        vec![
            taken(),
            taken(),
            metadata("tvdb", "tvdb"),
            Answer::reply(500, "{}"),
        ],
    ] {
        let kept = scratch();
        let asked = answers.len();
        let (seerr, http) = seerr_keeping(answers, &kept);
        assert!(seerr
            .set_route_out(&wanted(&["api.themoviedb.org"]))
            .await
            .is_err());
        assert_eq!(http.requests().len(), asked);
        assert_eq!(kept_route(&kept), None);
    }
}

#[tokio::test]
async fn a_route_that_cannot_be_kept_is_refused() {
    let kept = scratch();
    assert!(std::fs::create_dir(kept.path().join(KEPT)).is_ok());
    let (seerr, http) = seerr_keeping(vec![taken(), taken(), metadata("tmdb", "tmdb")], &kept);
    assert!(matches!(
        seerr.set_route_out(&wanted(&[])).await,
        Err(Failure::Refused { .. })
    ));
    assert_eq!(http.requests().len(), 3);
}

#[tokio::test]
async fn what_cannot_be_read_is_refused_rather_than_guessed_at() {
    let kept = scratch();
    assert!(std::fs::write(kept.path().join(KEPT), "not json").is_ok());
    let (seerr, _) = seerr_keeping(
        vec![
            network(true, ""),
            main_settings(false),
            metadata("tmdb", "tmdb"),
        ],
        &kept,
    );
    assert!(matches!(
        seerr.route_out().await,
        Err(Failure::Refused { .. })
    ));

    for answers in [
        vec![Answer::reply(200, "{}")],
        vec![network(true, ""), Answer::reply(200, "[]")],
        vec![
            network(true, ""),
            main_settings(false),
            Answer::reply(200, "{}"),
        ],
    ] {
        let kept = scratch();
        let (seerr, _) = seerr_keeping(answers, &kept);
        assert!(seerr.route_out().await.is_err());
    }
    let kept = scratch();
    let (seerr, _) = seerr_keeping(vec![taken(), taken(), Answer::reply(200, "{}")], &kept);
    assert!(seerr.set_route_out(&wanted(&[])).await.is_err());
    assert_eq!(kept_route(&kept), None);
}

#[tokio::test]
async fn a_proxy_seerr_reaches_over_tls_is_answered_as_such() {
    let kept = scratch();
    let tls = Answer::reply(
        200,
        json!({"proxy": {
            "enabled": true, "hostname": "elsewhere", "port": 443, "useSsl": true,
            "user": "", "password": "", "bypassFilter": "", "bypassLocalAddresses": true
        }})
        .to_string(),
    );
    let (seerr, _) = seerr_keeping(
        vec![tls, main_settings(false), metadata("tmdb", "tmdb")],
        &kept,
    );
    assert_eq!(
        seerr.route_out().await.ok().and_then(|route| route.proxy),
        Some("https://elsewhere:443".to_owned())
    );
}
