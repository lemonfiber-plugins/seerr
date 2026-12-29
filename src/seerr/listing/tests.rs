use std::fs;
use std::time::{Duration, SystemTime};

use lemonfiber_fixtures::scratch::Scratch;

use super::{kept, DATED, LIST, NAMING_NOTHING};

fn day_of(at: &std::path::Path) -> Option<SystemTime> {
    fs::metadata(at).and_then(|held| held.modified()).ok()
}

#[test]
fn a_list_naming_nothing_is_kept_far_ahead_and_taken_away_once_seerr_may_fetch_its_own() {
    let seerr = Scratch::new("listing-kept");
    let list = seerr.path().join(LIST);

    assert!(kept(seerr.path(), false).is_ok());
    assert_eq!(
        fs::read_to_string(&list).ok().as_deref(),
        Some(NAMING_NOTHING)
    );
    assert_eq!(day_of(&list), Some(SystemTime::UNIX_EPOCH + DATED));

    assert!(kept(seerr.path(), true).is_ok());
    assert!(!list.exists());
    assert!(kept(seerr.path(), true).is_ok());
}

#[test]
fn one_cut_off_as_it_was_written_or_dated_otherwise_is_put_right() {
    for held in ["", "<!-- lemonfiber", NAMING_NOTHING] {
        let seerr = Scratch::new("listing-cut-off");
        let list = seerr.path().join(LIST);
        assert!(fs::write(&list, held).is_ok());

        assert!(kept(seerr.path(), false).is_ok());

        assert_eq!(
            fs::read_to_string(&list).ok().as_deref(),
            Some(NAMING_NOTHING)
        );
        assert_eq!(day_of(&list), Some(SystemTime::UNIX_EPOCH + DATED));
    }
}

#[test]
fn another_list_keeps_what_it_holds_and_is_dated_ahead_only_while_seerr_may_not_fetch_one() {
    let longer = format!("{NAMING_NOTHING}<!-- and more -->");
    for held in ["<anime-list><anime anidbid=\"1\"/></anime-list>", &longer] {
        let seerr = Scratch::new("listing-another");
        let list = seerr.path().join(LIST);
        let fetched_on = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let ahead = SystemTime::UNIX_EPOCH + DATED;
        assert!(fs::write(&list, held).is_ok());
        assert!(super::dated(&list, fetched_on).is_ok());

        for (fetched, day) in [
            (true, fetched_on),
            (false, ahead),
            (false, ahead),
            (true, SystemTime::UNIX_EPOCH),
            (true, SystemTime::UNIX_EPOCH),
            (false, ahead),
        ] {
            assert!(kept(seerr.path(), fetched).is_ok());
            assert_eq!(fs::read_to_string(&list).ok().as_deref(), Some(held));
            assert_eq!(day_of(&list), Some(day));
        }
    }
}

#[test]
fn a_link_is_never_followed_and_nothing_else_in_the_directory_is_touched() {
    let seerr = Scratch::new("listing-link");
    let settings = seerr.path().join("settings.json");
    assert!(fs::write(&settings, "").is_ok());
    assert!(std::os::unix::fs::symlink(&settings, seerr.path().join(LIST)).is_ok());

    for fetched in [false, true] {
        assert!(kept(seerr.path(), fetched).is_ok());
    }

    assert_eq!(fs::read_to_string(&settings).ok().as_deref(), Some(""));
    assert!(fs::symlink_metadata(seerr.path().join(LIST)).is_ok_and(|held| held.is_symlink()));
}

#[test]
fn a_directory_that_is_not_there_or_is_none_is_an_error() {
    let seerr = Scratch::new("listing-nowhere");

    assert!(kept(&seerr.path().join("gone"), false).is_err());

    let plain = seerr.path().join("plain");
    assert!(std::fs::write(&plain, "a file").is_ok());
    assert!(kept(&plain, false).is_err());
}
