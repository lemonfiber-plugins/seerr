//! The manifest, as the core at the pinned commit reads it.

#[test]
fn the_pinned_core_refuses_nothing_in_the_manifest() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/plugin.toml"))
        .unwrap_or_default();
    let read: Result<lemonfiber_plugin::Manifest, _> = toml::from_str(&text);
    let refused: Vec<String> = match read {
        Ok(manifest) => lemonfiber_plugin::refusals(&manifest, &[])
            .into_iter()
            .map(|violation| format!("{}: {}", violation.location, violation.message))
            .collect(),
        Err(why) => vec![why.to_string()],
    };
    assert!(refused.is_empty(), "{refused:#?}");
}

fn hosts_of(table: &toml::Table) -> Vec<String> {
    table
        .get("hosts")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|host| host.get("host").and_then(toml::Value::as_str))
        .map(str::to_owned)
        .collect()
}

#[test]
fn seerr_reaches_its_catalogue_always_plex_tv_only_as_owner_and_nothing_else_unless_a_setting_opens_it(
) {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/plugin.toml"))
        .unwrap_or_default();
    let manifest: toml::Table = toml::from_str(&text).unwrap_or_default();
    let egress = manifest
        .get("service")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .find(|service| service.get("id").and_then(toml::Value::as_str) == Some("seerr"))
        .and_then(|service| service.get("egress"))
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    assert_eq!(hosts_of(&egress), ["api.themoviedb.org"]);
    let opens: Vec<toml::Table> = egress
        .get("opens")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table)
        .cloned()
        .collect();
    assert!(!opens.is_empty());
    for one in &opens {
        let hosts = hosts_of(one);
        let settings = one
            .get("settings")
            .and_then(toml::Value::as_array)
            .map_or(0, Vec::len);
        if let Some(mode) = one.get("plex_link").and_then(toml::Value::as_str) {
            assert_eq!(
                (mode, hosts.as_slice()),
                ("owner", ["plex.tv".to_owned()].as_slice())
            );
            assert_eq!(settings, 0);
        } else {
            assert!(settings > 0, "{hosts:?} is opened by no setting");
            assert!(!hosts.iter().any(|host| host == "plex.tv"), "{hosts:?}");
        }
    }
}
