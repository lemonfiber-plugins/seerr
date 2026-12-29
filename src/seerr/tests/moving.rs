//! Seerr's owner moving to another media server over a Seerr that keeps what it is told, as
//! Seerr 3.5.2 does: cut off after each write in turn, asked every time whom it would sign in.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use lemonfiber_fixtures::scratch::Scratch;
use lemonfiber_fixtures::support::FixedRandom;
use lemonfiber_ports::http::{Http, Method, Request, Response, Unreachable};
use lemonfiber_ports::service::{
    Credential, Endpoint, Failure, IdentitySource, Protocol, Requests,
};
use serde_json::{json, Value};

use super::super::Seerr;
use super::client::source;

const ROUTE: &str = "http://request-gate:8080/emby";

const FORMER: &str = "562d12d2b38740ff916e962eeda91150";

const CHOSEN: &str = "67d83118de56474e90926eb1b8b59d2e";

/// What a Seerr holds of its media server and its owner.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    host: String,
    number: u64,
    offered: bool,
    owner: String,
}

impl Held {
    /// One the core has pointed at Emby, its owner still Jellyfin's, its page signing members
    /// in where `offered`.
    fn pointed(offered: bool) -> Self {
        Self {
            host: "request-gate".to_owned(),
            number: 2,
            offered,
            owner: FORMER.to_owned(),
        }
    }

    /// The same, moved.
    fn moved(offered: bool) -> Self {
        Self {
            number: 3,
            owner: CHOSEN.to_owned(),
            ..Self::pointed(offered)
        }
    }

    /// Whether it signs somebody in through a media server of their own naming.
    fn takes_a_stranger(&self) -> bool {
        self.host.is_empty() && (self.number == 4 || self.offered)
    }
}

/// A Seerr that keeps what it is told and answers nothing any more after `writes` writes, the
/// last of them carried out and its answer lost.
struct Keeping {
    held: Mutex<Held>,
    writes: usize,
    made: AtomicUsize,
    opened: AtomicUsize,
    refusing: Option<&'static str>,
}

impl Keeping {
    fn of(held: Held, writes: usize) -> Arc<Self> {
        Self::refusing(held, writes, None)
    }

    fn refusing(held: Held, writes: usize, refusing: Option<&'static str>) -> Arc<Self> {
        Arc::new(Self {
            held: Mutex::new(held),
            writes,
            made: AtomicUsize::new(0),
            opened: AtomicUsize::new(0),
            refusing,
        })
    }

    fn now(&self) -> Held {
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn read(&self, path: &str) -> Value {
        let held = self.now();
        match path {
            "/auth/me" => json!({
                "id": 1, "permissions": 2, "jellyfinUserId": held.owner,
                "userType": if held.owner == CHOSEN { 4 } else { 3 },
            }),
            "/settings/public" => json!({"initialized": true, "mediaServerType": held.number}),
            "/settings/main" => {
                json!({"mediaServerType": held.number, "mediaServerLogin": held.offered})
            }
            "/settings/jellyfin" => json!({
                "ip": held.host, "port": 8080, "useSsl": false, "urlBase": "/emby",
                "apiKey": "a-gate-token",
            }),
            "/settings/jellyfin/users" => json!([{"username": "operator", "id": CHOSEN}]),
            _ => json!({"email": "admin@lemonfiber.local"}),
        }
    }

    fn write(&self, path: &str, body: &Value) -> bool {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        match path {
            "/settings/main" => {
                if let Some(number) = body.get("mediaServerType").and_then(Value::as_u64) {
                    held.number = number;
                }
                if let Some(offered) = body.get("mediaServerLogin").and_then(Value::as_bool) {
                    held.offered = offered;
                }
            }
            "/auth/jellyfin" => {
                if held.number != 4 || held.host.is_empty() {
                    return false;
                }
                CHOSEN.clone_into(&mut held.owner);
                held.number = 3;
                held.host.clear();
            }
            "/settings/jellyfin" => {
                body.get("ip")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .clone_into(&mut held.host);
            }
            _ => return false,
        }
        if held.takes_a_stranger() {
            self.opened.fetch_add(1, Ordering::Relaxed);
        }
        true
    }
}

fn answer(status: u16, body: &Value) -> Response {
    Response {
        status,
        headers: Vec::new(),
        body: body.to_string(),
    }
}

#[async_trait]
impl Http for Keeping {
    async fn send(&self, request: &Request) -> Result<Response, Unreachable> {
        let path = request
            .url
            .trim_start_matches("http://seerr:5055/api/v1")
            .to_owned();
        let gone = || Unreachable {
            url: request.url.clone(),
            reason: "the connection was cut".to_owned(),
            attempts: 1,
            connected: true,
        };
        if self.made.load(Ordering::Relaxed) >= self.writes {
            return Err(gone());
        }
        if request.method == Method::Get {
            return Ok(answer(200, &self.read(&path)));
        }
        if self.refusing == Some(path.as_str()) {
            return Ok(answer(500, &json!({"message": "Something went wrong."})));
        }
        let body = request
            .body
            .as_deref()
            .and_then(|body| serde_json::from_str(body).ok())
            .unwrap_or_default();
        let taken = self.write(&path, &body);
        if self.made.fetch_add(1, Ordering::Relaxed) + 1 >= self.writes {
            return Err(gone());
        }
        Ok(answer(if taken { 200 } else { 500 }, &json!({})))
    }
}

fn scratch() -> Scratch {
    static TAKEN: AtomicUsize = AtomicUsize::new(0);
    Scratch::new(&format!(
        "seerr-moving-{}",
        TAKEN.fetch_add(1, Ordering::Relaxed)
    ))
}

/// An adapter over `http`, started on what `kept` holds.
fn adapter(http: &Arc<Keeping>, kept: &Path) -> Seerr {
    Seerr::new(
        http.clone(),
        "http://seerr:5055",
        Arc::new("owner-key".to_owned()),
        kept,
        kept,
        Arc::new(FixedRandom(None)),
    )
}

fn emby() -> IdentitySource {
    IdentitySource {
        protocol: Protocol("emby".to_owned()),
        ..source(ROUTE)
    }
}

fn noted(kept: &Scratch) -> bool {
    kept.path().join("moving.json").exists()
}

/// Whether the core has yet to be told that Seerr's page signs members in again.
fn untold(kept: &Scratch) -> bool {
    std::fs::read_to_string(kept.path().join("switched-on.json"))
        .is_ok_and(|held| held == r#"["sign-in-page"]"#)
}

/// Every write a whole move makes.
const WRITES: usize = 4;

/// Never cut off.
const NEVER: usize = usize::MAX;

#[tokio::test]
async fn a_move_ends_as_it_began_but_for_its_owner_and_leaves_no_note() {
    for offered in [true, false] {
        let kept = scratch();
        let http = Keeping::of(Held::pointed(offered), NEVER);

        let moved = adapter(&http, kept.path()).establish(&emby()).await;

        assert!(moved.is_ok(), "{moved:?}");
        assert_eq!(http.now(), Held::moved(offered));
        assert_eq!(http.made.load(Ordering::Relaxed), WRITES);
        assert_eq!(http.opened.load(Ordering::Relaxed), 0);
        assert!(!noted(&kept));
    }
}

/// **Cut off after any of its writes, a move opens Seerr to nobody and is put right.** The
/// adapter dies there with the answer lost, and one started after it asks something else
/// first, or moves the owner again.
#[tokio::test]
async fn a_move_cut_off_anywhere_opens_seerr_to_nobody_and_the_next_call_puts_it_right() {
    for offered in [true, false] {
        for writes in 1..=WRITES {
            let kept = scratch();
            let cut = Keeping::of(Held::pointed(offered), writes);
            assert!(adapter(&cut, kept.path()).establish(&emby()).await.is_err());
            assert_eq!(cut.opened.load(Ordering::Relaxed), 0, "after {writes}");
            assert!(!cut.now().takes_a_stranger(), "after {writes}");
            assert!(noted(&kept), "after {writes}");

            let http = Keeping::of(cut.now(), NEVER);
            let started = adapter(&http, kept.path());
            assert!(started.media_server_link().await.is_ok());
            assert_eq!(http.now().host, "request-gate", "after {writes}");
            assert_eq!(http.now().offered, offered, "after {writes}");
            assert_ne!(http.now().number, 4, "after {writes}");
            assert!(!noted(&kept), "after {writes}");

            let moved = started.establish(&emby()).await;
            assert!(moved.is_ok(), "after {writes}: {moved:?}");
            assert_eq!(http.now(), Held::moved(offered), "after {writes}");
            assert!(!untold(&kept), "after {writes}");
            assert_eq!(http.opened.load(Ordering::Relaxed), 0, "after {writes}");
        }
    }
}

/// A move Seerr refuses part of puts the rest right all the same, and keeps its note for as
/// long as anything is left.
#[tokio::test]
async fn each_half_is_put_right_whether_or_not_the_other_is() {
    let kept = scratch();
    let http = Keeping::refusing(Held::pointed(true), NEVER, Some("/auth/jellyfin"));
    assert!(adapter(&http, kept.path())
        .establish(&emby())
        .await
        .is_err());
    assert_eq!(http.now(), Held::pointed(true));
    assert!(!noted(&kept));

    let kept = scratch();
    let http = Keeping::refusing(Held::pointed(true), NEVER, Some("/settings/jellyfin"));
    let started = adapter(&http, kept.path());
    assert!(started.establish(&emby()).await.is_err());
    let stranded = Held {
        host: String::new(),
        offered: false,
        ..Held::moved(true)
    };
    assert_eq!(http.now(), stranded);
    assert!(noted(&kept));

    assert!(started.initialized().await.is_ok());
    assert!(started.establish(&emby()).await.is_err());
    assert_eq!(http.now(), stranded);
    assert_eq!(http.opened.load(Ordering::Relaxed), 0);

    let http = Keeping::of(stranded, NEVER);
    assert!(adapter(&http, kept.path()).mended().await.is_ok());
    assert_eq!(http.now(), Held::moved(true));
    assert!(!noted(&kept));
}

/// What cannot be noted first is not begun.
#[tokio::test]
async fn nothing_is_moved_where_what_seerr_holds_cannot_be_noted() {
    let kept = scratch();
    let http = Keeping::of(Held::pointed(true), NEVER);
    let nowhere = adapter(&http, &kept.path().join("not-there"));

    assert!(matches!(
        nowhere.establish(&emby()).await,
        Err(Failure::Refused { detail, .. }) if detail.contains("could not be kept")
    ));
    assert_eq!(http.now(), Held::pointed(true));
}

/// **The owner's password goes to the media server it is for and to no other**, and an owner
/// is not said to be settled where Seerr reaches another address, or none.
#[tokio::test]
async fn nobody_is_signed_in_and_nothing_is_said_settled_at_another_address_than_the_named() {
    for held in [
        Held {
            host: "evil".to_owned(),
            ..Held::pointed(true)
        },
        Held {
            host: String::new(),
            ..Held::moved(false)
        },
        Held {
            host: "evil".to_owned(),
            ..Held::moved(true)
        },
    ] {
        let kept = scratch();
        let http = Keeping::of(held.clone(), NEVER);

        let refused = adapter(&http, kept.path()).establish(&emby()).await;

        let said = if held.host.is_empty() {
            "reaches no media server"
        } else {
            "reaches another media server"
        };
        assert!(
            matches!(&refused, Err(Failure::Refused { detail, .. })
                if detail.contains(said) && !detail.contains("evil")),
            "{refused:?}"
        );
        assert_eq!(http.now(), held);
        assert_eq!(http.made.load(Ordering::Relaxed), 0);
    }
}

#[tokio::test]
async fn a_damaged_note_keeps_seerr_shut_until_its_owner_is_moved_again_and_says_how() {
    for note in ["", "{", r#"{"number":2}"#] {
        for members_sign_in in [true, false] {
            let kept = scratch();
            assert!(std::fs::write(kept.path().join("moving.json"), note).is_ok());
            let shut = Held {
                number: 4,
                ..Held::pointed(false)
            };
            let http = Keeping::of(shut.clone(), NEVER);
            let seerr = adapter(&http, kept.path());

            let told = seerr.mended().await;
            assert!(
                matches!(&told, Err(Failure::Refused { detail, .. })
                    if detail.contains("nobody can sign in to Seerr")
                        && detail.contains("moving.json")
                        && detail.contains("`lemonfiber seed`")),
                "{told:?}"
            );
            assert_eq!(http.now(), shut);

            let source = IdentitySource {
                members_sign_in,
                ..emby()
            };
            let moved = seerr.establish(&source).await;
            assert!(moved.is_ok(), "{note}: {moved:?}");
            assert_eq!(http.now(), Held::moved(members_sign_in));
            assert_eq!(http.opened.load(Ordering::Relaxed), 0);
            assert!(!noted(&kept));
            assert_eq!(untold(&kept), members_sign_in);
        }
    }
}

#[tokio::test]
async fn a_damaged_note_stays_until_everything_is_right_and_seerr_opens_to_nobody_meanwhile() {
    for writes in 1..=WRITES {
        let kept = scratch();
        let note = kept.path().join("moving.json");
        assert!(std::fs::write(&note, "{").is_ok());
        let cut = Keeping::of(Held::pointed(false), writes);

        let moved = adapter(&cut, kept.path()).establish(&emby()).await;

        assert!(moved.is_err(), "after {writes}: {moved:?}");
        assert_eq!(cut.opened.load(Ordering::Relaxed), 0, "after {writes}");
        assert!(!cut.now().takes_a_stranger(), "after {writes}");
        assert_eq!(std::fs::read_to_string(&note).ok().as_deref(), Some("{"));
    }
}

#[tokio::test]
async fn over_a_damaged_note_the_owner_has_yet_to_sign_in() {
    let kept = Scratch::new("seerr-damaged-due");
    assert!(std::fs::write(kept.path().join("moving.json"), "{").is_ok());
    let http = Keeping::of(Held::moved(false), usize::MAX);
    let source = IdentitySource {
        credential: None,
        ..emby()
    };
    let due = adapter(&http, kept.path()).owner_due(&source).await;
    assert_eq!(due.ok(), Some(true));
    assert!(kept.path().join("moving.json").exists());
}

#[tokio::test]
async fn over_a_damaged_note_a_refused_sign_in_leaves_seerr_shut_and_the_note_there() {
    let kept = scratch();
    assert!(std::fs::write(kept.path().join("moving.json"), "{").is_ok());
    let http = Keeping::refusing(Held::pointed(false), NEVER, Some("/auth/jellyfin"));

    let moved = adapter(&http, kept.path()).establish(&emby()).await;

    assert!(moved.is_err(), "{moved:?}");
    let now = http.now();
    assert_eq!(
        (now.host.as_str(), now.offered, now.owner.as_str()),
        ("request-gate", false, FORMER)
    );
    assert_ne!(now.number, 4);
    assert_eq!(http.opened.load(Ordering::Relaxed), 0);
    assert!(noted(&kept));
    assert!(!untold(&kept));
}

#[tokio::test]
async fn over_a_damaged_note_a_seerr_reaching_nothing_is_not_opened_and_stays_as_it_is() {
    let kept = scratch();
    assert!(std::fs::write(kept.path().join("moving.json"), "{").is_ok());
    let nowhere = Held {
        host: String::new(),
        number: 3,
        ..Held::pointed(false)
    };
    let http = Keeping::of(nowhere.clone(), NEVER);

    let moved = adapter(&http, kept.path()).establish(&emby()).await;

    assert!(
        matches!(&moved, Err(Failure::Refused { detail, .. })
            if detail.contains("reaches no media server") && !detail.contains("another")),
        "{moved:?}"
    );
    assert_eq!(http.now(), nowhere);
    assert_eq!(http.opened.load(Ordering::Relaxed), 0);
    assert!(noted(&kept));
}

#[tokio::test]
async fn over_a_damaged_note_a_seerr_pointed_at_the_chosen_server_again_is_put_right() {
    let kept = scratch();
    assert!(std::fs::write(kept.path().join("moving.json"), "{").is_ok());
    let nowhere = Held {
        host: String::new(),
        number: 3,
        ..Held::pointed(false)
    };
    let http = Keeping::of(nowhere, NEVER);
    let seerr = adapter(&http, kept.path());
    let route = Endpoint {
        host: "request-gate".to_owned(),
        port: 8080,
        base: "/emby".to_owned(),
    };

    assert!(seerr.establish(&emby()).await.is_err());
    assert!(seerr.link_media_server(&route, "a-new-token").await.is_ok());
    let moved = seerr.establish(&emby()).await;

    assert!(moved.is_ok(), "{moved:?}");
    assert_eq!(http.now(), Held::moved(true));
    assert_eq!(http.opened.load(Ordering::Relaxed), 0);
    assert!(!noted(&kept));
}

#[tokio::test]
async fn over_a_damaged_note_a_key_moves_nobody_and_seerr_stays_as_it_is() {
    let kept = scratch();
    assert!(std::fs::write(kept.path().join("moving.json"), "{").is_ok());
    let http = Keeping::of(Held::pointed(false), NEVER);
    let keyed = IdentitySource {
        credential: Some(Credential::ApiKey("a-gate-token".to_owned())),
        ..emby()
    };

    let moved = adapter(&http, kept.path()).establish(&keyed).await;

    assert!(
        matches!(&moved, Err(Failure::Refused { detail, .. })
            if detail.contains("`lemonfiber seed`")),
        "{moved:?}"
    );
    assert_eq!(http.now(), Held::pointed(false));
    assert!(noted(&kept));
}

#[tokio::test]
async fn over_a_damaged_note_seerr_stays_shut_where_its_page_going_on_cannot_be_noted() {
    let kept = scratch();
    assert!(std::fs::write(kept.path().join("moving.json"), "{").is_ok());
    assert!(std::fs::create_dir(kept.path().join("switched-on.json")).is_ok());
    let http = Keeping::of(Held::pointed(false), NEVER);

    let moved = adapter(&http, kept.path()).establish(&emby()).await;

    assert!(
        matches!(&moved, Err(Failure::Refused { detail, .. })
            if detail.contains("could not be kept or read")),
        "{moved:?}"
    );
    assert_eq!(http.now(), Held::moved(false));
    assert!(noted(&kept));
}

#[tokio::test]
async fn a_note_that_cannot_be_opened_is_not_taken_for_a_damaged_one() {
    let kept = scratch();
    assert!(std::fs::create_dir(kept.path().join("moving.json")).is_ok());
    let http = Keeping::of(Held::pointed(true), NEVER);
    let seerr = adapter(&http, kept.path());

    for told in [seerr.mended().await, seerr.establish(&emby()).await] {
        assert!(
            matches!(&told, Err(Failure::Refused { detail, .. })
                if detail.contains("could not be kept or read") && !detail.contains("seed")),
            "{told:?}"
        );
    }
    assert_eq!(http.now(), Held::pointed(true));
}
