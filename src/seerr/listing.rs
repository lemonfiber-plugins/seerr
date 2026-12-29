//! The list Seerr matches anime by, kept in Seerr's directory while Seerr may not fetch it.
//!
//! Seerr fetches that list before it looks through any library, and looks through none where
//! it cannot have it. A list naming nothing, dated far ahead, is one it neither fetches again
//! nor stops on.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Where Seerr keeps the list, beneath its directory.
const LIST: &str = "anime-list.xml";

/// The list kept there: one entry, since Seerr reads none without any, naming nothing.
const NAMING_NOTHING: &str =
    "<!-- lemonfiber keeps this while Seerr may not fetch the anime list. -->\n\
     <anime-list><anime anidbid=\"0\"/></anime-list>\n";

/// The day it is dated: 1 January 2099, in seconds. Seerr fetches a list a day old.
const DATED: Duration = Duration::from_secs(4_070_908_800);

/// What is at the list's place in Seerr's directory.
#[derive(Debug, PartialEq, Eq)]
enum There {
    /// Nothing.
    Nothing,
    /// The list lemonfiber keeps, whole or cut off as it was written.
    Ours,
    /// Another list, one Seerr fetched while it might among them.
    Another,
    /// No list: a link, or a directory.
    NoList,
}

/// The list kept in `directory`, Seerr's own, where Seerr may not fetch it, and taken away
/// where `fetched` says it may. Another list there keeps what it holds: it is dated far ahead
/// while Seerr may not fetch a newer one, and that date is taken off once it may.
///
/// # Errors
///
/// Returns the [`io::Error`] of a directory that cannot be read or written.
pub fn kept(directory: &Path, fetched: bool) -> io::Result<()> {
    let list = directory.join(LIST);
    let ahead = SystemTime::UNIX_EPOCH + DATED;
    match (there(&list)?, fetched) {
        (There::Nothing, false) => written(&mut File::create_new(list)?),
        (There::Ours, true) => fs::remove_file(list),
        (There::Ours, false) => written(&mut OpenOptions::new().write(true).open(list)?),
        (There::Another, false) => dated(&list, ahead),
        (There::Another, true) if fs::metadata(&list)?.modified()? == ahead => {
            dated(&list, SystemTime::UNIX_EPOCH)
        }
        (There::NoList, _) | (There::Nothing | There::Another, true) => Ok(()),
    }
}

/// What is at `list`, a link never followed.
fn there(list: &Path) -> io::Result<There> {
    match fs::symlink_metadata(list) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(There::Nothing),
        Err(why) => Err(why),
        Ok(held) if !held.is_file() => Ok(There::NoList),
        Ok(held) if held.len() > NAMING_NOTHING.len() as u64 => Ok(There::Another),
        Ok(_) if NAMING_NOTHING.as_bytes().starts_with(&fs::read(list)?) => Ok(There::Ours),
        Ok(_) => Ok(There::Another),
    }
}

/// `list` holding the entry that names nothing, dated far ahead.
fn written(list: &mut File) -> io::Result<()> {
    list.write_all(NAMING_NOTHING.as_bytes())?;
    list.set_modified(SystemTime::UNIX_EPOCH + DATED)
}

/// `list` dated `day`, what it holds left as it is.
fn dated(list: &Path, day: SystemTime) -> io::Result<()> {
    OpenOptions::new().write(true).open(list)?.set_modified(day)
}

#[cfg(test)]
mod tests;
