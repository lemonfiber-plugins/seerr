use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Approving, Asking, Quota};

use super::client::{scripted, sent};

#[tokio::test]
async fn a_change_to_the_household_s_setting_moves_only_members_under_it_for_both_kinds() {
    let (seerr, http) = scripted(vec![
        (
            200,
            r#"{"defaultPermissions":32,"defaultQuotas":{"movie":{"quotaLimit":3,"quotaDays":7},"tv":{"quotaLimit":3,"quotaDays":7}}}"#,
        ),
        (
            200,
            r#"{"pageInfo":{"results":6},"results":[{"id":1,"permissions":2},{"id":7,"permissions":32},{"id":8,"permissions":32},{"id":9,"permissions":32},{"id":10,"permissions":32},{"id":11,"permissions":288}]}"#,
        ),
        (
            200,
            r#"{"username":"ana","movieQuotaLimit":3,"movieQuotaDays":7}"#,
        ),
        (
            200,
            r#"{"movieQuotaLimit":3,"movieQuotaDays":7,"tvQuotaLimit":1,"tvQuotaDays":7}"#,
        ),
        (
            200,
            r#"{"tvQuotaLimit":3,"tvQuotaDays":7,"movieQuotaLimit":10}"#,
        ),
        (200, "{}"),
        (200, "{}"),
        (200, "{}"),
        (
            200,
            r#"{"username":"ana","movieQuotaLimit":3,"movieQuotaDays":7}"#,
        ),
        (200, "{}"),
        (200, "{}"),
        (200, "{}"),
    ]);
    assert!(seerr
        .set_asking(&Asking {
            approves_own: true,
            quota: Some(Quota {
                requests: 5,
                days: 7
            }),
        })
        .await
        .is_ok());
    let requests = sent(&http);
    assert_eq!(requests.len(), 12);
    let written: Vec<&str> = requests
        .iter()
        .filter(|(method, _, _)| *method == Method::Post)
        .map(|(_, path, _)| path.as_str())
        .collect();
    assert_eq!(
        written,
        [
            "/api/v1/settings/main",
            "/api/v1/user/7/settings/permissions",
            "/api/v1/user/7/settings/main",
            "/api/v1/user/10/settings/permissions",
        ]
    );
    let body = |nth: usize| {
        requests
            .get(nth)
            .and_then(|(_, _, body)| body.as_deref())
            .and_then(|body| serde_json::from_str::<serde_json::Value>(body).ok())
    };
    assert_eq!(body(7), Some(serde_json::json!({"permissions": 160})));
    assert_eq!(
        body(9),
        Some(serde_json::json!({
            "username": "ana",
            "movieQuotaLimit": null,
            "movieQuotaDays": null,
            "tvQuotaLimit": null,
            "tvQuotaDays": null
        }))
    );
}

#[tokio::test]
async fn a_member_under_the_household_approves_as_it_does_and_is_written_only_where_that_changes() {
    let held = r#"{"defaultPermissions":160}"#;
    let page = r#"{"pageInfo":{"results":1},"results":[{"id":7,"permissions":160}]}"#;
    let (seerr, http) = scripted(vec![
        (200, held),
        (200, page),
        (200, "{}"),
        (200, "{}"),
        (200, "{}"),
        (200, "{}"),
    ]);
    assert!(seerr
        .set_asking(&Asking {
            approves_own: false,
            quota: None,
        })
        .await
        .is_ok());
    let requests = sent(&http);
    assert_eq!(requests.len(), 6);
    assert_eq!(
        requests.get(4).and_then(|(_, _, body)| body.as_deref()),
        Some(r#"{"permissions":32}"#)
    );
    let (seerr, http) = scripted(vec![
        (200, held),
        (200, page),
        (200, "{}"),
        (200, "{}"),
        (200, "{}"),
    ]);
    assert!(seerr
        .set_asking(&Asking {
            approves_own: true,
            quota: None,
        })
        .await
        .is_ok());
    assert_eq!(
        sent(&http)
            .iter()
            .filter(|(method, _, _)| *method == Method::Post)
            .count(),
        1
    );
}
