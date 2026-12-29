//! Seerr asked to follow what arrives over one that keeps its libraries and targets as Seerr
//! 3.5.2 does: a sync lists what the media server holds, off unless Seerr held it on.

use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use lemonfiber_fixtures::scratch::Scratch;
use lemonfiber_fixtures::support::FixedRandom;
use lemonfiber_ports::http::{Http, Method, Request, Response, Unreachable};
use lemonfiber_ports::media::Kind;
use lemonfiber_ports::service::{Arrivals, Endpoint, Failure, LeftOff, RegisteredTarget, Requests};
use serde_json::{json, Value};

use super::{moving, FORGOTTEN, SEEN, SWITCHED_OFF, THE_REST};
use crate::seerr::Seerr;

const FILMS: &str = "f137a2dd21bbc1b99aa5c0f6bf02a805";

const SERIES: &str = "a656b907eb3a73532e40e44b968d0225";

const KIDS: &str = "7e64e319657a9516ec78490da03edccb";

const JELLYFIN: u64 = 2;

const PLEX: u64 = 1;

/// A Seerr: the media server it reaches with the libraries that one holds, and what it lists.
struct State {
    number: u64,
    server: &'static str,
    there: Vec<(&'static str, &'static str, &'static str)>,
    listed: Vec<Value>,
    radarr: Vec<Value>,
    scans: Vec<String>,
    /// A path no call to comes through, and the status it answers instead.
    refusing: Option<(&'static str, u16)>,
}

struct Held(Mutex<State>);

impl Held {
    /// One reaching a Jellyfin that holds films, series and music, with one target.
    fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(State {
            number: JELLYFIN,
            server: "a-jellyfin",
            there: vec![
                (FILMS, "Films", "movie"),
                (SERIES, "Series", "show"),
                ("music", "Music", "music"),
            ],
            listed: Vec::new(),
            radarr: vec![json!({
                "id": 0, "name": "Radarr", "hostname": "request-gate", "port": 8080,
                "baseUrl": "/movies", "apiKey": "a-gate-token", "tags": [7],
            })],
            scans: Vec::new(),
            refusing: None,
        })))
    }

    fn now(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether Seerr looks in the library `id`.
    fn looks_in(&self, id: &str) -> bool {
        self.now()
            .listed
            .iter()
            .any(|one| one["id"] == id && one["enabled"] == true)
    }

    /// Somebody switching the library `id` off in Seerr.
    fn switched_off(&self, id: &str) {
        for one in &mut self.now().listed {
            if one["id"] == id {
                enable(one, false);
            }
        }
    }

    /// How many looks through whole libraries were started.
    fn scans(&self) -> usize {
        self.now().scans.len()
    }
}

/// `library`, as Seerr lists it, looked in or not.
fn enable(library: &mut Value, on: bool) {
    if let Some(fields) = library.as_object_mut() {
        fields.insert("enabled".to_owned(), json!(on));
    }
}

impl State {
    fn answer(&mut self, method: Method, path: &str, body: &Value) -> (u16, Value) {
        if let Some((refused, status)) = self.refusing {
            if path == refused {
                return (status, json!({"message": "SYNC_ERROR"}));
            }
        }
        let settings = if self.number == PLEX {
            "/settings/plex"
        } else {
            "/settings/jellyfin"
        };
        if path == "/settings/public" {
            return (
                200,
                json!({"initialized": true, "mediaServerType": self.number}),
            );
        }
        if path == settings {
            let id = if self.number == PLEX {
                "machineId"
            } else {
                "serverId"
            };
            return (200, json!({ id: self.server }));
        }
        if path == "/settings/radarr" {
            return (200, json!(self.radarr));
        }
        if path == "/settings/radarr/0" {
            let mut target = body.clone();
            if let Some(fields) = target.as_object_mut() {
                fields.insert("id".to_owned(), json!(0));
            }
            self.radarr = vec![target];
            return (200, json!({}));
        }
        if let Some(job) = path.strip_prefix("/settings/jobs/") {
            self.scans.push(job.to_owned());
            return (200, json!({}));
        }
        match path.strip_prefix(settings).unwrap_or_default() {
            "/library" => (200, json!(self.listed)),
            "/library/sync" => {
                self.synced();
                (200, json!(self.listed))
            }
            at if method == Method::Put => {
                let id = at.trim_start_matches("/library/");
                for one in &mut self.listed {
                    if one["id"] == id {
                        enable(one, body["enabled"] == true);
                    }
                }
                (200, json!({}))
            }
            _ => (404, json!({"message": "Not found"})),
        }
    }

    fn synced(&mut self) {
        self.listed = self
            .there
            .iter()
            .map(|(id, name, kind)| {
                let on = self
                    .listed
                    .iter()
                    .any(|one| one["id"] == *id && one["enabled"] == true);
                json!({"id": id, "name": name, "type": kind, "enabled": on})
            })
            .collect();
    }
}

#[async_trait]
impl Http for Held {
    async fn send(&self, request: &Request) -> Result<Response, Unreachable> {
        let path = request.url.trim_start_matches("http://seerr:5055/api/v1");
        let body = request
            .body
            .as_deref()
            .and_then(|body| serde_json::from_str(body).ok())
            .unwrap_or_default();
        let (status, body) = self.now().answer(request.method, path, &body);
        Ok(Response {
            status,
            headers: Vec::new(),
            body: body.to_string(),
        })
    }
}

fn adapter(held: &Arc<Held>, kept: &Path) -> Seerr {
    Seerr::new(
        held.clone(),
        "http://seerr:5055",
        Arc::new("owner-key".to_owned()),
        kept,
        kept,
        Arc::new(FixedRandom(None)),
    )
}

/// The target Seerr holds under `id`, as lemonfiber names it.
fn target(id: &str) -> RegisteredTarget {
    RegisteredTarget {
        id: id.to_owned(),
        at: Endpoint {
            host: "request-gate".to_owned(),
            port: 8080,
            base: "/movies".to_owned(),
        },
        key: "a-gate-token".to_owned(),
        kind: Kind::Movies,
    }
}

async fn followed(held: &Arc<Held>, kept: &Scratch) -> Result<Arrivals, Failure> {
    adapter(held, kept.path())
        .follow_arrivals(&[target("0")], &[])
        .await
}

/// `on` switched on and `left` left off, each for `why`.
fn said(on: &[&str], left: &[&str], why: &str) -> Arrivals {
    Arrivals {
        on: on.iter().map(|one| (*one).to_owned()).collect(),
        left: left
            .iter()
            .map(|one| LeftOff {
                name: (*one).to_owned(),
                why: why.to_owned(),
            })
            .collect(),
        besides: Vec::new(),
    }
}

#[tokio::test]
async fn every_library_of_films_and_series_and_the_target_are_switched_on_and_looked_through_once()
{
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-first"));

    assert_eq!(
        followed(&held, &kept).await.ok(),
        Some(said(&["Radarr", "Films", "Series"], &[], ""))
    );
    assert!(held.looks_in(FILMS) && held.looks_in(SERIES) && !held.looks_in("music"));
    assert_eq!(held.now().scans, ["jellyfin-full-scan/run"]);
    let radarr = held.now().radarr.clone();
    assert!(
        matches!(radarr.as_slice(), [one] if one["syncEnabled"] == true && one["tags"] == json!([7])),
        "{radarr:?}"
    );

    assert_eq!(followed(&held, &kept).await.ok(), Some(Arrivals::default()));
    assert_eq!(held.scans(), 1);
}

#[tokio::test]
async fn a_library_switched_off_stays_off_and_one_added_since_is_switched_on() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-off"));
    let first = followed(&held, &kept).await;
    assert!(first.is_ok(), "{first:?}");
    held.switched_off(FILMS);
    held.now().there.push((KIDS, "Kids", "movie"));

    assert_eq!(
        followed(&held, &kept).await.ok(),
        Some(said(&["Kids"], &["Films"], SWITCHED_OFF))
    );
    assert!(!held.looks_in(FILMS) && held.looks_in(KIDS));
    assert_eq!(held.scans(), 2);
    assert_eq!(
        followed(&held, &kept).await.ok(),
        Some(said(&[], &["Films"], SWITCHED_OFF))
    );
    assert_eq!(held.scans(), 2);
}

#[tokio::test]
async fn a_library_of_another_media_server_never_counts_as_seen() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-moved"));
    let first = followed(&held, &kept).await;
    assert!(first.is_ok(), "{first:?}");
    held.switched_off(FILMS);
    held.now().server = "an-emby";

    assert_eq!(
        followed(&held, &kept).await.ok(),
        Some(said(&["Films"], &[], ""))
    );
    assert_eq!(held.scans(), 2);

    held.now().server = "a-jellyfin";
    held.switched_off(SERIES);
    assert_eq!(
        followed(&held, &kept).await.ok(),
        Some(said(&[], &["Series"], SWITCHED_OFF))
    );
    assert_eq!(held.scans(), 2);
}

#[tokio::test]
async fn where_what_it_has_seen_is_lost_nothing_seerr_lists_is_switched_on_and_that_is_said() {
    for contents in [None, Some("{\"a-jellyfin\":")] {
        let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-lost"));
        let first = followed(&held, &kept).await;
        assert!(first.is_ok(), "{first:?}");
        held.switched_off(FILMS);
        let list = kept.path().join(SEEN);
        let changed = match contents {
            None => std::fs::remove_file(&list),
            Some(contents) => std::fs::write(&list, contents),
        };
        assert!(changed.is_ok(), "{changed:?}");

        assert_eq!(
            followed(&held, &kept).await.ok(),
            Some(said(&[], &["Films"], FORGOTTEN))
        );
        assert!(!held.looks_in(FILMS));
        assert_eq!(
            followed(&held, &kept).await.ok(),
            Some(said(&[], &["Films"], SWITCHED_OFF))
        );
        assert_eq!(held.scans(), 1);
    }
}

#[tokio::test]
async fn a_library_seerr_itself_forgot_is_switched_on_again() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-forgot"));
    let first = followed(&held, &kept).await;
    assert!(first.is_ok(), "{first:?}");
    held.now().listed.clear();

    assert_eq!(
        followed(&held, &kept).await.ok(),
        Some(said(&["Films", "Series"], &[], ""))
    );
}

#[tokio::test]
async fn a_look_through_that_did_not_start_is_said_and_owed_until_it_does() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-owed"));
    held.now().refusing = Some(("/settings/jobs/jellyfin-full-scan/run", 500));

    let arrivals = followed(&held, &kept).await.unwrap_or_default();
    assert_eq!(arrivals.on, ["Radarr", "Films", "Series"]);
    assert!(
        matches!(arrivals.left.as_slice(), [one] if one.name == THE_REST),
        "{arrivals:?}"
    );
    let again = followed(&held, &kept).await;
    assert!(again.is_err(), "{again:?}");

    held.now().refusing = None;
    assert_eq!(followed(&held, &kept).await.ok(), Some(Arrivals::default()));
    assert_eq!(held.scans(), 1);
    assert_eq!(followed(&held, &kept).await.ok(), Some(Arrivals::default()));
    assert_eq!(held.scans(), 1);
}

#[tokio::test]
async fn a_plex_is_followed_by_its_own_settings_and_its_own_job() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-plex"));
    held.now().number = PLEX;

    assert_eq!(
        followed(&held, &kept).await.ok(),
        Some(said(&["Radarr", "Films", "Series"], &[], ""))
    );
    assert_eq!(held.now().scans, ["plex-full-scan/run"]);
}

#[tokio::test]
async fn a_media_server_without_a_library_leaves_nothing_to_say_and_one_unnamed_is_refused() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-empty"));
    held.now().refusing = Some(("/settings/jellyfin/library/sync", 404));
    assert_eq!(
        followed(&held, &kept).await.ok(),
        Some(said(&["Radarr"], &[], ""))
    );
    assert_eq!(held.scans(), 0);

    for (number, server) in [(4, "a-jellyfin"), (JELLYFIN, "")] {
        {
            let mut now = held.now();
            now.number = number;
            now.server = server;
        }
        let refused = followed(&held, &kept).await;
        assert!(
            matches!(refused, Err(Failure::Refused { .. })),
            "{refused:?}"
        );
    }
}

#[tokio::test]
async fn a_library_under_an_id_that_would_name_another_path_is_not_asked_for() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-id"));
    held.now().there = vec![("../main", "Films", "movie")];
    held.now().radarr = vec![json!({"id": 0, "syncEnabled": true})];

    let refused = followed(&held, &kept).await;
    assert!(
        matches!(refused, Err(Failure::Refused { .. })),
        "{refused:?}"
    );
    assert_eq!(held.scans(), 0);
}

#[tokio::test]
async fn what_it_has_seen_is_refused_where_it_cannot_be_read_or_kept() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-unkept"));
    held.now().radarr = vec![json!({"id": 0, "syncEnabled": true})];
    let made = std::fs::create_dir(kept.path().join(SEEN));
    assert!(made.is_ok(), "{made:?}");
    let refused = followed(&held, &kept).await;
    assert!(
        matches!(refused, Err(Failure::Refused { .. })),
        "{refused:?}"
    );

    let gone = adapter(&held, &kept.path().join("nowhere"))
        .follow_arrivals(&[], &[])
        .await;
    assert!(matches!(gone, Err(Failure::Refused { .. })), "{gone:?}");
    assert!(!held.looks_in(FILMS));
}

#[tokio::test]
async fn what_else_was_switched_on_is_named_until_it_is_heard_and_another_name_changes_nothing() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-heard"));
    let noted = std::fs::write(kept.path().join("switched-on.json"), "[\"sign-in-page\"]");
    assert!(noted.is_ok(), "{noted:?}");
    let seerr = adapter(&held, kept.path());
    let page = vec![moving::PAGE_ON.to_owned()];

    for heard in [Vec::new(), vec!["another".to_owned()]] {
        let named = seerr.follow_arrivals(&[], &heard).await.ok();
        assert_eq!(named.map(|one| one.besides), Some(page.clone()));
    }
    for heard in [page, Vec::new()] {
        let named = seerr.follow_arrivals(&[], &heard).await.ok();
        assert_eq!(named, Some(Arrivals::default()));
    }
}

/// A directory nothing can be written in or taken from keeps what was not told, and nothing
/// is switched on.
#[tokio::test]
async fn a_directory_that_takes_no_change_is_refused_with_nothing_switched_on() {
    let (held, kept) = (Held::new(), Scratch::new("seerr-arriving-sealed"));
    held.now().radarr = vec![json!({"id": 0, "syncEnabled": true})];
    let noted = std::fs::write(kept.path().join("switched-on.json"), "[\"sign-in-page\"]");
    assert!(noted.is_ok(), "{noted:?}");
    let sealed = std::fs::set_permissions(kept.path(), Permissions::from_mode(0o500));
    let seerr = adapter(&held, kept.path());

    let mut refused = Vec::new();
    for heard in [vec![moving::PAGE_ON.to_owned()], Vec::new()] {
        refused.push(seerr.follow_arrivals(&[], &heard).await);
    }

    let opened = std::fs::set_permissions(kept.path(), Permissions::from_mode(0o700));
    assert!(sealed.is_ok() && opened.is_ok(), "{sealed:?} {opened:?}");
    assert!(
        refused
            .iter()
            .all(|one| matches!(one, Err(Failure::Refused { .. }))),
        "{refused:?}"
    );
    assert!(kept.path().join("switched-on.json").exists());
    assert!(!held.looks_in(FILMS));
}
