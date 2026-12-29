use std::os::unix::fs::{symlink, PermissionsExt as _};
use std::path::PathBuf;
use std::sync::Arc;

use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_fixtures::scratch::Scratch;
use lemonfiber_fixtures::support::FixedRandom;
use lemonfiber_ports::service::{Failure, Requests as _};

use super::{without_a_secret, SETTINGS};
use crate::seerr::Seerr;

/// What Seerr's settings hold here, its own way of writing them and a field no release names
/// included.
const HELD: &str = "{\n \"clientId\": \"one\",\n \"sessionSecret\": \"signs \\\"them\\\"\",\n \
     \"main\": {\n  \"apiKey\": \"a-key\",\n  \"sessionSecret\": \"not this one\"\n },\n \
     \"added\": [1.0, 2e3, \"\\u00e9\"]\n}";

/// The same with the secret Seerr signs its sessions with emptied.
const EMPTIED: &str = "{\n \"clientId\": \"one\",\n \"sessionSecret\": \"\",\n \
     \"main\": {\n  \"apiKey\": \"a-key\",\n  \"sessionSecret\": \"not this one\"\n },\n \
     \"added\": [1.0, 2e3, \"\\u00e9\"]\n}";

/// A directory called `name` holding `held` as Seerr's settings, under `mode`.
fn sharing(name: &str, held: &str, mode: u32) -> (Scratch, PathBuf) {
    let shared = Scratch::new(name);
    let settings = shared.path().join(SETTINGS);
    assert!(std::fs::write(&settings, held).is_ok());
    let permitted = std::fs::Permissions::from_mode(mode);
    assert!(std::fs::set_permissions(&settings, permitted).is_ok());
    (shared, settings)
}

/// A Seerr that `answers`, whose directory is `shared`.
fn seerr(shared: &Scratch, answers: Answer) -> (Seerr, Arc<Fake>) {
    let http = Fake::always(answers);
    let seerr = Seerr::new(
        http.clone(),
        "http://seerr:5055",
        Arc::new("owner-key".to_owned()),
        shared.path(),
        shared.path(),
        Arc::new(FixedRandom(None)),
    );
    (seerr, http)
}

/// Seerr stopped.
fn stopped() -> Answer {
    Answer::unreached("connection refused")
}

/// What `ended` was refused with.
fn refusal(ended: Result<(), Failure>) -> String {
    match ended {
        Err(Failure::Refused { detail, .. }) => detail,
        other => unreachable!("a refusal was expected, not {other:?}"),
    }
}

#[tokio::test]
async fn a_stopped_seerr_loses_the_secret_its_sessions_are_signed_with_and_nothing_else() {
    for mode in [0o644, 0o600] {
        let (shared, settings) = sharing("sessions-ended", HELD, mode);
        let (seerr, http) = seerr(&shared, stopped());

        assert!(seerr.end_sessions().await.is_ok());
        assert!(seerr.end_sessions().await.is_ok(), "a second time");

        assert_eq!(
            std::fs::read_to_string(&settings).ok().as_deref(),
            Some(EMPTIED)
        );
        let kept = std::fs::metadata(&settings).map(|held| held.permissions().mode() & 0o7777);
        assert_eq!(kept.ok(), Some(mode));
        let beside = std::fs::read_dir(shared.path()).map(Iterator::count);
        assert_eq!(beside.ok(), Some(1), "nothing is left beside it");
        assert!(http.requests().iter().all(|one| one.body.is_none()));
    }
}

#[tokio::test]
async fn a_seerr_that_still_answers_or_takes_a_connection_is_refused_and_keeps_its_secret() {
    for answers in [
        Answer::reply(200, "{}"),
        Answer::reply(503, ""),
        Answer::went_quiet("it said nothing"),
    ] {
        let (shared, settings) = sharing("sessions-answering", HELD, 0o644);
        let (seerr, _) = seerr(&shared, answers);

        assert!(refusal(seerr.end_sessions().await).starts_with("Seerr still answers"));
        assert_eq!(
            std::fs::read_to_string(&settings).ok().as_deref(),
            Some(HELD)
        );
    }
}

#[tokio::test]
async fn settings_that_are_not_seerrs_are_refused_and_left_as_they_are() {
    for held in [
        "",
        "not json",
        "[]",
        r#"{"main":{}}"#,
        r#"{"sessionSecret":"one"}"#,
        r#"{"main":{},"sessionSecret":7}"#,
        r#"{"main":"one","sessionSecret":"one"}"#,
    ] {
        let (shared, settings) = sharing("sessions-others", held, 0o644);
        let (seerr, _) = seerr(&shared, stopped());

        let refused = refusal(seerr.end_sessions().await);
        assert!(refused.contains("not in the shape expected"), "{refused}");
        assert_eq!(
            std::fs::read_to_string(&settings).ok().as_deref(),
            Some(held)
        );
    }
}

#[tokio::test]
async fn settings_others_may_change_and_a_link_in_their_place_are_refused() {
    let (shared, settings) = sharing("sessions-open", HELD, 0o666);
    let refused = refusal(seerr(&shared, stopped()).0.end_sessions().await);
    assert!(refused.contains("others may write to it"), "{refused}");
    assert_eq!(
        std::fs::read_to_string(&settings).ok().as_deref(),
        Some(HELD)
    );

    let (outside, elsewhere) = sharing("sessions-elsewhere", HELD, 0o644);
    let linked = Scratch::new("sessions-linked");
    assert!(symlink(&elsewhere, linked.path().join(SETTINGS)).is_ok());
    let refused = refusal(seerr(&linked, stopped()).0.end_sessions().await);
    assert!(refused.contains("could not be read"), "{refused}");
    assert_eq!(
        std::fs::read_to_string(&elsewhere).ok().as_deref(),
        Some(HELD)
    );
    drop(outside);

    let empty = Scratch::new("sessions-missing");
    let refused = refusal(seerr(&empty, stopped()).0.end_sessions().await);
    assert!(refused.contains("not in the shape expected"), "{refused}");
}

#[tokio::test]
async fn a_directory_that_takes_no_file_is_said_and_the_settings_stay() {
    let (shared, settings) = sharing("sessions-closed", HELD, 0o644);
    let closed = |mode: u32| {
        let permitted = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(shared.path(), permitted).is_ok()
    };
    assert!(closed(0o555));

    let refused = refusal(seerr(&shared, stopped()).0.end_sessions().await);

    assert!(closed(0o755));
    assert!(refused.contains("read or written"), "{refused}");
    assert_eq!(
        std::fs::read_to_string(&settings).ok().as_deref(),
        Some(HELD)
    );
}

#[tokio::test]
async fn a_refusal_never_says_the_secret_or_the_key() {
    let (shared, _) = sharing("sessions-unsaid", HELD, 0o666);
    let refused = refusal(seerr(&shared, stopped()).0.end_sessions().await);
    assert!(!refused.contains("signs") && !refused.contains("a-key"));
}

#[test]
fn a_secret_said_twice_is_emptied_where_seerr_reads_it() {
    let twice = r#"{"sessionSecret":"first","main":{},"sessionSecret":"last"}"#;
    assert_eq!(
        without_a_secret(twice).as_deref(),
        Some(r#"{"sessionSecret":"first","main":{},"sessionSecret":""}"#)
    );
}
