//! Seerr set up through Emby, and its owner moved there from Jellyfin. What Seerr answers is
//! what Seerr 3.5.2 answered over an Emby 4.11 and a Jellyfin 10.11.

use std::sync::Arc;

use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Credential, Failure, IdentitySource, Protocol, Requests};

use super::client::{scripted, seerr, sent, source};

/// Where Seerr reaches Emby, as the core names the request gate's route to it.
const ROUTE: &str = "http://request-gate:8080/emby";

/// Seerr's owner as Jellyfin's administrator made them.
const AT_JELLYFIN: &str = r#"{"permissions":2,"warnings":[],"id":1,"jellyfinUsername":"operator",
"jellyfinUserId":"562d12d2b38740ff916e962eeda91150","userType":3,"displayName":"operator"}"#;

/// Seerr's owner as Emby's administrator made them.
const AT_EMBY: &str = r#"{"permissions":2,"warnings":[],"id":1,"jellyfinUsername":"operator",
"jellyfinUserId":"67d83118de56474e90926eb1b8b59d2e","userType":4,"displayName":"operator"}"#;

/// Emby's accounts, as Seerr reads them there.
const EMBYS: &str = r#"[
{"username":"ana","id":"99b03c9b5ea34f6dbc0e103a8322c238","email":"ana"},
{"username":"operator","id":"67d83118de56474e90926eb1b8b59d2e","email":"operator"}]"#;

/// Where Seerr reaches Emby, as it holds it.
const LINK: &str = r#"{"name":"house","ip":"request-gate","port":8080,"useSsl":false,
"urlBase":"/emby","externalHostname":"","libraries":[],
"serverId":"0e7f705d6022422c83166422e8ad0d81","apiKey":"a-gate-token"}"#;

/// What Seerr's owner is held to.
const OWNERS: &str = r#"{"email":"admin@lemonfiber.local","locale":"nl","discoverRegion":null}"#;

const JELLYFIN: &str = r#"{"initialized":true,"mediaServerType":2}"#;

const EMBY: &str = r#"{"initialized":true,"mediaServerType":3}"#;

fn emby(at: &str) -> IdentitySource {
    IdentitySource {
        protocol: Protocol("emby".to_owned()),
        ..source(at)
    }
}

/// A Seerr whose owner is `owner`, that takes the household's media server to be `public`,
/// reads `accounts` there and answers a sign-in with `signed_in`.
fn holding(
    owner: &'static str,
    public: &'static str,
    accounts: Answer,
    signed_in: Answer,
) -> Arc<Fake> {
    Fake::by_route(vec![
        (Method::Get, "/auth/me", Answer::reply(200, owner)),
        (Method::Get, "/settings/public", Answer::reply(200, public)),
        (Method::Get, "/settings/jellyfin/users", accounts),
        (Method::Get, "/settings/jellyfin", Answer::reply(200, LINK)),
        (
            Method::Get,
            "/user/1/settings/main",
            Answer::reply(200, OWNERS),
        ),
        (Method::Post, "/settings/main", Answer::reply(200, "{}")),
        (Method::Post, "/auth/jellyfin", signed_in),
        (Method::Post, "/settings/jellyfin", Answer::reply(200, LINK)),
    ])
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

/// The household's media server written as `number`.
fn numbered(number: u8) -> (String, serde_json::Value) {
    (
        "/settings/main".to_owned(),
        serde_json::json!({ "mediaServerType": number }),
    )
}

#[tokio::test]
async fn the_owner_of_a_fresh_seerr_signs_in_through_emby() {
    let (seerr, http) = scripted(vec![(403, ""), (200, AT_EMBY)]);
    assert!(seerr.establish(&emby(ROUTE)).await.is_ok());
    assert_eq!(
        written(&http),
        [(
            "/auth/jellyfin".to_owned(),
            serde_json::json!({
                "username": "admin", "password": "a-password", "hostname": "request-gate",
                "port": 8080, "useSsl": false, "urlBase": "/emby",
                "email": "admin@lemonfiber.local", "serverType": 3,
            })
        )]
    );
}

#[tokio::test]
async fn setup_through_emby_is_finished_with_a_key_on_a_seerr_that_holds_emby() {
    let mut keyed = emby(ROUTE);
    keyed.credential = Some(Credential::ApiKey("the-key".to_owned()));
    let (seerr, http) = scripted(vec![
        (200, EMBY),
        (200, LINK),
        (200, LINK),
        (200, "{}"),
        (200, "{}"),
    ]);
    assert!(seerr.configure_identity(&keyed).await.is_ok());
    assert_eq!(
        written(&http).last().map(|(path, _)| path.as_str()),
        Some("/settings/initialize")
    );

    let (elsewhere, http) = scripted(vec![(200, JELLYFIN)]);
    assert!(matches!(
        elsewhere.configure_identity(&keyed).await,
        Err(Failure::Refused { .. })
    ));
    assert!(written(&http).is_empty());
}

#[tokio::test]
async fn an_owner_moved_by_a_sign_in_whose_answer_was_lost_is_not_signed_in_twice() {
    let http = holding(
        AT_EMBY,
        JELLYFIN,
        Answer::reply(200, EMBYS),
        Answer::reply(500, ""),
    );
    assert!(seerr(&http).establish(&emby(ROUTE)).await.is_ok());
    assert_eq!(written(&http), [numbered(3)]);
}

#[tokio::test]
async fn an_owner_the_media_server_holds_is_left_as_it_is() {
    let http = holding(
        AT_EMBY,
        EMBY,
        Answer::reply(200, EMBYS),
        Answer::reply(500, ""),
    );
    assert!(seerr(&http).establish(&emby(ROUTE)).await.is_ok());
    assert!(written(&http).is_empty());
}

#[tokio::test]
async fn a_media_server_that_does_not_say_whom_it_holds_moves_nobody() {
    for unsaid in [Answer::reply(502, ""), Answer::reply(200, "[]")] {
        let settled = holding(AT_EMBY, EMBY, unsaid.clone(), Answer::reply(500, ""));
        assert!(seerr(&settled).establish(&emby(ROUTE)).await.is_ok());
        assert!(written(&settled).is_empty());

        let moving = holding(AT_JELLYFIN, JELLYFIN, unsaid, Answer::reply(500, ""));
        assert!(seerr(&moving).establish(&emby(ROUTE)).await.is_err());
        assert!(written(&moving).is_empty());
    }
}

#[tokio::test]
async fn an_owner_is_not_signed_in_again_while_seerr_reaches_the_former_media_server() {
    let former = r#"[{"username":"operator","id":"562d12d2-b387-40ff-916e-962eeda91150"}]"#;
    let http = holding(
        AT_JELLYFIN,
        JELLYFIN,
        Answer::reply(200, former),
        Answer::reply(500, ""),
    );
    assert!(matches!(
        seerr(&http).establish(&emby(ROUTE)).await,
        Err(Failure::Refused { detail, .. }) if detail.contains("another media server")
    ));
    assert!(written(&http).is_empty());
}

#[tokio::test]
async fn an_owner_of_no_media_server_is_left_and_one_on_plex_is_refused_by_name() {
    let own = holding(
        r#"{"id":1,"permissions":2,"jellyfinUserId":null,"userType":2}"#,
        JELLYFIN,
        Answer::reply(500, ""),
        Answer::reply(500, ""),
    );
    assert!(seerr(&own).establish(&emby(ROUTE)).await.is_ok());
    assert!(written(&own).is_empty());

    let plex = holding(
        r#"{"id":1,"permissions":2,"plexId":1001,"userType":1}"#,
        r#"{"initialized":true,"mediaServerType":1}"#,
        Answer::reply(500, ""),
        Answer::reply(500, ""),
    );
    assert!(matches!(
        seerr(&plex).establish(&emby(ROUTE)).await,
        Err(Failure::Refused { detail, .. }) if detail.contains("Plex")
    ));
    assert!(written(&plex).is_empty());
}

/// `source` as it is asked about, carrying no credential.
fn unnamed(source: IdentitySource) -> IdentitySource {
    IdentitySource {
        credential: None,
        ..source
    }
}

/// **An owner the media server does not hold is due a sign-in, and nobody else is.** Asking
/// writes nothing and signs nobody in.
#[tokio::test]
async fn whether_the_owner_has_yet_to_sign_in_is_told_and_nothing_is_written() {
    let own = r#"{"id":1,"permissions":2,"jellyfinUserId":null,"userType":2}"#;
    let on_plex = r#"{"initialized":true,"mediaServerType":1}"#;
    for (owner, public, accounts, due) in [
        (AT_JELLYFIN, JELLYFIN, EMBYS, true),
        (AT_JELLYFIN, EMBY, EMBYS, true),
        (AT_EMBY, EMBY, EMBYS, false),
        (AT_EMBY, JELLYFIN, EMBYS, false),
        (own, JELLYFIN, EMBYS, false),
        (AT_JELLYFIN, on_plex, EMBYS, false),
    ] {
        let http = holding(
            owner,
            public,
            Answer::reply(200, accounts),
            Answer::reply(200, "{}"),
        );
        let told = seerr(&http).owner_due(&unnamed(emby(ROUTE))).await;
        assert_eq!(told.ok(), Some(due), "{owner} {public}");
        assert!(written(&http).is_empty());
    }
}

/// Where Seerr cannot read whom the media server holds, it is refused rather than guessed,
/// whichever media server it takes the household's for.
#[tokio::test]
async fn an_owner_whose_account_cannot_be_looked_up_is_not_said_to_have_signed_in() {
    for public in [EMBY, JELLYFIN] {
        for unsaid in [Answer::reply(502, ""), Answer::reply(200, "[]")] {
            let http = holding(AT_EMBY, public, unsaid, Answer::reply(200, "{}"));
            assert!(seerr(&http).owner_due(&unnamed(emby(ROUTE))).await.is_err());
            assert!(written(&http).is_empty());
        }
    }
}

#[tokio::test]
async fn a_seerr_without_an_owner_is_due_one_and_one_that_does_not_answer_is_not_guessed_at() {
    let (fresh, http) = scripted(vec![(403, "")]);
    assert_eq!(
        fresh.owner_due(&unnamed(emby(ROUTE))).await.ok(),
        Some(true)
    );
    assert!(written(&http).is_empty());

    let (quiet, _) = scripted(vec![(500, "")]);
    assert!(quiet.owner_due(&unnamed(emby(ROUTE))).await.is_err());

    let (asked, http) = scripted(Vec::new());
    let elsewhere = |protocol: &str| IdentitySource {
        protocol: Protocol(protocol.to_owned()),
        ..unnamed(emby(ROUTE))
    };
    assert_eq!(asked.owner_due(&elsewhere("plex")).await.ok(), Some(false));
    assert!(matches!(
        asked.owner_due(&elsewhere("kodi")).await,
        Err(Failure::Unsupported { .. })
    ));
    assert!(http.requests().is_empty());
}

/// **Handed no password, Seerr is put right as far as that goes**: the number is written, an
/// owner on Plex is refused by name, and one due a sign-in is refused with nothing sent.
#[tokio::test]
async fn an_owner_is_held_to_the_media_server_without_a_password_as_far_as_that_goes() {
    let numbering = holding(
        AT_EMBY,
        JELLYFIN,
        Answer::reply(200, EMBYS),
        Answer::reply(500, ""),
    );
    assert!(seerr(&numbering)
        .establish(&unnamed(emby(ROUTE)))
        .await
        .is_ok());
    assert_eq!(written(&numbering), [numbered(3)]);

    for (public, why) in [
        (r#"{"initialized":true,"mediaServerType":1}"#, "Plex"),
        (JELLYFIN, "no name and password was handed over"),
    ] {
        let http = holding(
            AT_JELLYFIN,
            public,
            Answer::reply(200, EMBYS),
            Answer::reply(200, "{}"),
        );
        assert!(matches!(
            seerr(&http).establish(&unnamed(emby(ROUTE))).await,
            Err(Failure::Refused { detail, .. }) if detail.contains(why)
        ));
        assert!(written(&http).is_empty(), "{why}");
    }
}

/// **An owner who is not due a sign-in is signed in nowhere**, though Seerr is held to the
/// media server without a credential.
#[tokio::test]
async fn an_owner_not_due_a_sign_in_is_signed_in_nowhere() {
    let http = holding(
        AT_EMBY,
        EMBY,
        Answer::reply(200, EMBYS),
        Answer::reply(200, "{}"),
    );
    let seerr = seerr(&http);
    let source = unnamed(emby(ROUTE));
    assert_eq!(seerr.owner_due(&source).await.ok(), Some(false));
    assert!(seerr.establish(&source).await.is_ok());
    assert!(written(&http).is_empty());
}

/// **Seerr is said to have no owner only where it says so itself**: not where it refuses the
/// key though it was set up, not while it starts, and not over an answer that leaves it out.
#[tokio::test]
async fn seerr_has_no_owner_only_where_it_says_so_itself() {
    let fresh = r#"{"initialized":false,"mediaServerType":4}"#;
    for (answers, owned, asked) in [
        (vec![(200, fresh), (403, "")], Some(false), 2),
        (vec![(200, fresh), (200, AT_JELLYFIN)], Some(true), 2),
        (vec![(200, JELLYFIN)], Some(true), 1),
        (vec![(503, "")], None, 1),
        (vec![(200, "starting")], None, 1),
        (vec![(200, r#"{"mediaServerType":4}"#)], None, 1),
        (vec![(403, "")], None, 1),
        (vec![(200, fresh), (503, "")], None, 2),
    ] {
        let said = format!("{answers:?}");
        let (seerr, http) = scripted(answers);
        assert_eq!(seerr.owned().await.ok(), owned, "{said}");
        let requests = http.requests();
        assert_eq!(requests.len(), asked, "{said}");
        assert!(
            requests
                .first()
                .is_some_and(|first| first.headers.is_empty()
                    && first.url.ends_with("/api/v1/settings/public")),
            "{said}"
        );
    }
}
