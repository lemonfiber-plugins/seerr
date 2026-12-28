//! An account for each member at the media server the household moved to, and what the one
//! they left hands on to it. What Seerr answers is what Seerr 3.5.2 answered over an Emby
//! 4.11 and a Jellyfin 10.11.

use std::sync::Arc;

use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Failure, Requests};

use super::client::{drawing, seerr, sent};

/// Ana, as Emby holds her.
const ANA: &str = "99b03c9b5ea34f6dbc0e103a8322c238";

/// Emby's accounts, as Seerr reads them there.
const THERE: &str = r#"[
{"username":"ana","id":"99b03c9b5ea34f6dbc0e103a8322c238","email":"ana"},
{"username":"operator","id":"67d83118de56474e90926eb1b8b59d2e","email":"operator"}]"#;

const EMBY: &str = r#"{"initialized":true,"mediaServerType":3}"#;

/// Seerr's owner on Emby.
const OWNER: &str = r#"{"id":1,"permissions":2,"email":"admin@lemonfiber.local",
"jellyfinUsername":"operator","jellyfinUserId":"67d83118de56474e90926eb1b8b59d2e"}"#;

/// Ana's account as she had it on Jellyfin, approving her own.
const BEFORE: &str = r#"{"id":2,"permissions":160,"email":"ana","jellyfinUsername":"ana",
"jellyfinUserId":"e584080bf2544a53a64aaa4c2e12a5b6"}"#;

/// The account Seerr makes for Ana's on Emby.
const AFTER: &str = r#"{"id":5,"permissions":32,"email":"ana","jellyfinUsername":"ana",
"jellyfinUserId":"99b03c9b5ea34f6dbc0e103a8322c238"}"#;

/// What Ana had asked for: a film and a series that wait, and a film that was approved.
const ASKED: &str = r#"{"pageInfo":{"pages":1,"pageSize":100,"results":3,"page":1},"results":[
{"id":3,"status":1,"type":"tv","is4k":false,"serverId":0,"profileId":4,"rootFolder":"/data/tv",
"languageProfileId":null,"tags":[7],"seasons":[{"id":1,"seasonNumber":1},{"id":2,"seasonNumber":3}]},
{"id":2,"status":1,"type":"movie","is4k":false,"serverId":null,"profileId":null,
"rootFolder":null,"languageProfileId":null,"tags":null,"seasons":[]},
{"id":1,"status":2,"type":"movie","is4k":false,"seasons":[]}]}"#;

/// The accounts `held`, as Seerr lists them.
fn listed(held: &[&str]) -> Answer {
    Answer::reply(
        200,
        format!(
            r#"{{"pageInfo":{{"results":{}}},"results":[{}]}}"#,
            held.len(),
            held.join(",")
        ),
    )
}

/// A Seerr on Emby holding `held`, where Emby holds `there`, that answers for Ana's account
/// on it with `made`.
fn holding(held: &[&str], there: &'static str, made: Answer) -> Arc<Fake> {
    beside(Vec::new(), held, there, made)
}

/// The same, each of `first` answered before anything else.
fn beside(
    first: Vec<(Method, &'static str, Answer)>,
    held: &[&str],
    there: &'static str,
    made: Answer,
) -> Arc<Fake> {
    let mut routes = first;
    routes.extend([
        (Method::Get, "/settings/public", Answer::reply(200, EMBY)),
        (
            Method::Get,
            "/settings/jellyfin/users",
            Answer::reply(200, there),
        ),
        (Method::Get, "/user/jellyfin/", made),
        (Method::Get, "/user/2/requests", Answer::reply(200, ASKED)),
        (
            Method::Get,
            "/user/2/settings/main",
            Answer::reply(
                200,
                r#"{"email":"ana","locale":"nl","movieQuotaLimit":3,"movieQuotaDays":7}"#,
            ),
        ),
        (
            Method::Get,
            "/user/5/settings/main",
            Answer::reply(200, r#"{"email":"ana","locale":""}"#),
        ),
        (Method::Get, "/settings/main", Answer::reply(200, "{}")),
        (Method::Get, "/user?", listed(held)),
        (Method::Put, "/request/", Answer::reply(200, "{}")),
        (
            Method::Post,
            "/import-from-jellyfin",
            Answer::reply(201, "[]"),
        ),
        (Method::Post, "", Answer::reply(200, "{}")),
    ]);
    Fake::by_route(routes)
}

/// Each write Seerr was sent, with what it carried.
fn written(http: &Fake) -> Vec<(String, serde_json::Value)> {
    sent(http)
        .into_iter()
        .filter(|(method, _, _)| *method != Method::Get)
        .map(|(_, path, body)| {
            let body = body
                .as_deref()
                .and_then(|body| serde_json::from_str(body).ok())
                .unwrap_or_default();
            (path.trim_start_matches("/api/v1").to_owned(), body)
        })
        .collect()
}

/// The address each write of an account's own settings left it known by.
fn addresses(http: &Fake) -> Vec<(String, String)> {
    written(http)
        .into_iter()
        .filter(|(path, _)| path.ends_with("/settings/main"))
        .filter_map(|(path, body)| Some((path, body.get("email")?.as_str()?.to_owned())))
        .collect()
}

/// Where each write went.
fn paths(http: &Fake) -> Vec<String> {
    written(http).into_iter().map(|(path, _)| path).collect()
}

async fn linked(http: &Arc<Fake>) -> Result<(), Failure> {
    seerr(http).link_members(&[ANA.to_owned()]).await
}

#[tokio::test]
async fn a_member_s_new_account_takes_over_what_waits_and_what_they_may_ask_for() {
    let http = holding(&[OWNER, BEFORE], THERE, Answer::reply(200, AFTER));
    assert!(linked(&http).await.is_ok());
    let main = |limit: serde_json::Value, days: serde_json::Value| {
        serde_json::json!({
            "email": "ana", "locale": "", "movieQuotaLimit": limit, "movieQuotaDays": days,
            "tvQuotaLimit": if days.is_null() { limit } else { serde_json::Value::Null },
            "tvQuotaDays": null,
        })
    };
    let left = |email: &str| {
        serde_json::json!({
            "email": email, "locale": "nl", "movieQuotaLimit": 3, "movieQuotaDays": 7,
            "tvQuotaLimit": null, "tvQuotaDays": null,
        })
    };
    assert_eq!(
        written(&http),
        [
            ("/user/2/settings/main", left("moving-2@lemonfiber.invalid")),
            (
                "/user/import-from-jellyfin",
                serde_json::json!({ "jellyfinUserIds": [ANA] })
            ),
            (
                "/user/5/settings/permissions",
                serde_json::json!({ "permissions": 0 })
            ),
            (
                "/user/5/settings/main",
                main(0.into(), serde_json::Value::Null)
            ),
            (
                "/request/3",
                serde_json::json!({
                    "mediaType": "tv", "userId": 5, "serverId": 0, "profileId": 4,
                    "rootFolder": "/data/tv", "tags": [7], "seasons": [1, 3],
                })
            ),
            (
                "/request/2",
                serde_json::json!({ "mediaType": "movie", "userId": 5 })
            ),
            ("/user/5/settings/main", main(3.into(), 7.into())),
            (
                "/user/5/settings/permissions",
                serde_json::json!({ "permissions": 160 })
            ),
            (
                "/user/2/settings/permissions",
                serde_json::json!({ "permissions": 0 })
            ),
            (
                "/user/2/settings/password",
                serde_json::json!({ "newPassword": "ab".repeat(32) })
            ),
            ("/user/2/settings/main", left("left-2@lemonfiber.invalid")),
        ]
        .map(|(path, body)| (path.to_owned(), body))
    );
}

#[tokio::test]
async fn a_household_that_never_moved_links_whom_seerr_does_not_hold_and_nothing_else() {
    let http = holding(&[OWNER], THERE, Answer::reply(200, AFTER));
    assert!(linked(&http).await.is_ok());
    assert_eq!(paths(&http), ["/user/import-from-jellyfin"]);

    let held = holding(&[OWNER, AFTER], THERE, Answer::reply(200, AFTER));
    assert!(linked(&held).await.is_ok());
    assert!(written(&held).is_empty());
}

#[tokio::test]
async fn a_takeover_that_was_cut_off_is_made_again_without_a_second_account() {
    let moving = r#"{"id":2,"permissions":160,"email":"moving-2@lemonfiber.invalid",
"jellyfinUsername":"ana","jellyfinUserId":"e584080bf2544a53a64aaa4c2e12a5b6"}"#;
    let http = holding(&[OWNER, moving, AFTER], THERE, Answer::reply(200, AFTER));
    assert!(linked(&http).await.is_ok());
    let paths = paths(&http);
    assert!(!paths.contains(&"/user/import-from-jellyfin".to_owned()));
    assert_eq!(
        paths.first().map(String::as_str),
        Some("/user/5/settings/permissions")
    );
    assert_eq!(
        addresses(&http).last().map(|(_, email)| email.as_str()),
        Some("left-2@lemonfiber.invalid")
    );

    let left = r#"{"id":2,"permissions":0,"email":"left-2@lemonfiber.invalid",
"jellyfinUsername":"ana","jellyfinUserId":"e584080bf2544a53a64aaa4c2e12a5b6"}"#;
    let done = holding(&[OWNER, left, AFTER], THERE, Answer::reply(200, AFTER));
    assert!(linked(&done).await.is_ok());
    assert!(written(&done).is_empty());
}

#[tokio::test]
async fn in_any_doubt_a_new_account_is_made_and_nothing_is_taken_over() {
    let other = r#"{"id":3,"permissions":32,"email":"ana@example.com","jellyfinUsername":"Ana",
"jellyfinUserId":"2cf699d9cf324df4bfe08bc6c45e4a6c"}"#;
    let twice = holding(&[OWNER, BEFORE, other], THERE, Answer::reply(200, AFTER));
    assert!(linked(&twice).await.is_ok());
    assert_eq!(
        paths(&twice),
        [
            "/user/2/settings/main",
            "/user/3/settings/main",
            "/user/import-from-jellyfin"
        ]
    );

    let two_there = r#"[{"username":"ana","id":"99b03c9b5ea34f6dbc0e103a8322c238"},
{"username":"Ana","id":"407063d0b6bf4e20b71bf1abc19577f8"}]"#;
    let namesakes = holding(&[OWNER, BEFORE], two_there, Answer::reply(200, AFTER));
    assert!(linked(&namesakes).await.is_ok());
    assert_eq!(
        paths(&namesakes),
        ["/user/2/settings/main", "/user/import-from-jellyfin"]
    );
}

#[tokio::test]
async fn an_administrator_s_account_hands_nothing_on_and_takes_nothing_over() {
    let administering = r#"{"id":2,"permissions":2,"email":"ana","jellyfinUsername":"ana",
"jellyfinUserId":"e584080bf2544a53a64aaa4c2e12a5b6"}"#;
    let from = holding(&[OWNER, administering], THERE, Answer::reply(200, AFTER));
    assert!(linked(&from).await.is_ok());
    assert_eq!(paths(&from), ["/user/import-from-jellyfin"]);

    let raised = r#"{"id":5,"permissions":2,"email":"ana","jellyfinUsername":"ana",
"jellyfinUserId":"99b03c9b5ea34f6dbc0e103a8322c238"}"#;
    let to = holding(&[OWNER, BEFORE, raised], THERE, Answer::reply(200, raised));
    assert!(linked(&to).await.is_ok());
    assert_eq!(paths(&to), ["/user/2/settings/main"]);
}

#[tokio::test]
async fn a_right_no_ordinary_member_has_stays_behind_and_one_given_since_is_kept() {
    let managing = r#"{"id":2,"permissions":184,"email":"ana","jellyfinUsername":"ana",
"jellyfinUserId":"e584080bf2544a53a64aaa4c2e12a5b6"}"#;
    let voting = r#"{"id":5,"permissions":1088,"email":"ana","jellyfinUsername":"ana",
"jellyfinUserId":"99b03c9b5ea34f6dbc0e103a8322c238"}"#;
    let http = holding(&[OWNER, managing], THERE, Answer::reply(200, voting));
    assert!(linked(&http).await.is_ok());
    assert_eq!(
        written(&http)
            .into_iter()
            .rfind(|(path, _)| path == "/user/5/settings/permissions")
            .map(|(_, body)| body),
        Some(serde_json::json!({ "permissions": 64 | 128 | 32 }))
    );
}

#[tokio::test]
async fn an_account_left_once_is_known_by_its_own_name_again_where_the_household_returns() {
    let returned = r#"{"id":5,"permissions":0,"email":"left-5@lemonfiber.invalid",
"jellyfinUsername":"ana","jellyfinUserId":"99b03c9b5ea34f6dbc0e103a8322c238"}"#;
    let moving = r#"{"id":2,"permissions":160,"email":"ana","jellyfinUsername":"ana",
"jellyfinUserId":"e584080bf2544a53a64aaa4c2e12a5b6"}"#;
    let http = holding(
        &[OWNER, moving, returned],
        THERE,
        Answer::reply(200, returned),
    );
    assert!(linked(&http).await.is_ok());
    assert_eq!(
        addresses(&http),
        [
            ("/user/2/settings/main", "moving-2@lemonfiber.invalid"),
            ("/user/5/settings/main", "ana"),
            ("/user/5/settings/main", "ana"),
            ("/user/2/settings/main", "left-2@lemonfiber.invalid"),
        ]
        .map(|(path, email)| (path.to_owned(), email.to_owned()))
    );
}

#[tokio::test]
async fn a_takeover_seerr_does_not_carry_out_is_a_failure() {
    let unmade = holding(&[OWNER, BEFORE], THERE, Answer::reply(404, ""));
    assert!(matches!(
        linked(&unmade).await,
        Err(Failure::Refused { detail, .. }) if detail.contains("made no account")
    ));

    let http = holding(&[OWNER, BEFORE], THERE, Answer::reply(200, AFTER));
    let undrawn = drawing(http.clone(), "owner-key".to_owned(), None);
    assert!(matches!(
        undrawn.link_members(&[ANA.to_owned()]).await,
        Err(Failure::Refused { detail, .. }) if detail.contains("randomness")
    ));
    assert!(!paths(&http).contains(&"/user/2/settings/permissions".to_owned()));
}

#[tokio::test]
async fn every_page_of_what_waits_is_read() {
    let page = |waiting: std::ops::Range<u32>| {
        let requests: Vec<String> = waiting
            .map(|id| format!(r#"{{"id":{id},"status":1,"type":"movie"}}"#))
            .collect();
        Answer::reply(200, format!(r#"{{"results":[{}]}}"#, requests.join(",")))
    };
    let http = Fake::by_route_in_turn(vec![
        (
            Method::Get,
            "/settings/public",
            vec![Answer::reply(200, EMBY)],
        ),
        (
            Method::Get,
            "/settings/jellyfin/users",
            vec![Answer::reply(200, THERE)],
        ),
        (
            Method::Get,
            "/user/jellyfin/",
            vec![Answer::reply(200, AFTER)],
        ),
        (
            Method::Get,
            "/user/2/requests",
            vec![page(0..100), page(100..101)],
        ),
        (
            Method::Get,
            "/settings/main",
            vec![Answer::reply(200, "{}")],
        ),
        (Method::Get, "/user?", vec![listed(&[OWNER, BEFORE])]),
        (Method::Put, "", vec![Answer::reply(200, "{}")]),
        (Method::Post, "", vec![Answer::reply(200, "{}")]),
    ]);
    assert!(linked(&http).await.is_ok());
    let moved = sent(&http)
        .into_iter()
        .filter(|(method, _, _)| *method == Method::Put)
        .count();
    assert_eq!(moved, 101);
}

/// What ana's new account is left able to ask for and held to, among what was `written`.
fn ends(http: &Fake) -> (Option<serde_json::Value>, Option<serde_json::Value>) {
    let last = |path: &str, field: &str| {
        written(http)
            .into_iter()
            .rfind(|(at, _)| at == path)
            .and_then(|(_, body)| body.get(field).cloned())
    };
    (
        last("/user/5/settings/permissions", "permissions"),
        last("/user/5/settings/main", "movieQuotaLimit"),
    )
}

/// **A request that will not come along stops neither the others nor the limits.** One Seerr
/// refuses to move stays with the account that was left and is named, once; one that did not
/// reach Seerr is tried again with the next link.
#[tokio::test]
async fn a_request_that_does_not_come_along_is_named_and_the_limits_are_back_all_the_same() {
    for (answered, stays) in [
        (Answer::reply(500, r#"{"message":"no"}"#), true),
        (
            Answer::reply(403, r#"{"message":"Movie Quota exceeded."}"#),
            true,
        ),
        (Answer::went_quiet("the connection was cut"), false),
    ] {
        let http = beside(
            vec![(Method::Put, "/request/3", answered)],
            &[OWNER, BEFORE],
            THERE,
            Answer::reply(200, AFTER),
        );

        let outcome = linked(&http).await;

        assert_eq!(
            matches!(&outcome, Err(Failure::Refused { detail, .. })
                if detail.contains("stays with the account they left: request 3")),
            stays,
            "{outcome:?}"
        );
        assert!(outcome.is_err());
        assert!(paths(&http).contains(&"/request/2".to_owned()));
        assert_eq!(ends(&http), (Some(160.into()), Some(3.into())));
        assert_eq!(
            addresses(&http)
                .last()
                .is_some_and(|(_, email)| email == "left-2@lemonfiber.invalid"),
            stays
        );
    }
}

/// **The new account asks for nothing while it is held to no limit**, also where its limits
/// cannot be written back: it is given nothing to ask with before they are.
#[tokio::test]
async fn the_new_account_may_ask_for_nothing_until_its_limits_are_back() {
    let http = beside(
        vec![(
            Method::Post,
            "/user/5/settings/main",
            Answer::reply(500, ""),
        )],
        &[OWNER, BEFORE],
        THERE,
        Answer::reply(200, AFTER),
    );

    assert!(linked(&http).await.is_err());

    assert_eq!(ends(&http).0, Some(0.into()));
    assert!(!paths(&http)
        .iter()
        .any(|path| path.starts_with("/request/")));
    assert!(!paths(&http).contains(&"/user/2/settings/permissions".to_owned()));
}
