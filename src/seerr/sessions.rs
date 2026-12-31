//! Every session at Seerr ended, everybody's, while Seerr stands stopped: the secret it signs
//! them with is emptied in its settings, and it makes itself another as it starts.
//!
//! Seerr reads that secret only as it starts, and writes all it holds back over the file each
//! time a setting is saved, so nothing is changed while it answers.

use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use lemonfiber_ports::service::Failure;
use serde_json::value::RawValue;

use super::{cause, Seerr};

/// The file Seerr keeps what it is set to in.
const SETTINGS: &str = "settings.json";

/// The field of it that is there whatever Seerr is set to.
const MAIN: &str = "main";

/// The field of it that holds the secret Seerr signs every session with.
const SECRET: &str = "sessionSecret";

/// The secret of a Seerr that is to make itself one as it starts.
const NONE: &str = "\"\"";

/// The bits of a file's mode that say who may do what with it.
const PERMISSIONS: u32 = 0o7777;

/// The permissions a file written through the shared directory can be given.
const WRITABLE: u32 = 0o644;

const STILL_ANSWERS: &str = "Seerr still answers, and its sessions end only while it is stopped, \
     so nothing was changed";

const NOT_ITS_SETTINGS: &str = "Seerr's settings are not in the shape expected, so nothing was \
     changed and nobody was signed out";

const NOT_AS_WRITTEN: &str = "settings.json in Seerr's configuration directory has another owner \
     than that directory, or others may write to it, so nothing was changed and nobody was \
     signed out: give it the directory's owner and mode 644";

const NOT_REACHED: &str = "Seerr's settings could not be read or written, so nobody was signed \
     out";

/// Every session ended, in the settings `directory` holds.
pub(super) async fn ended(seerr: &Seerr, directory: &Path) -> Result<(), Failure> {
    if seerr.still_there().await {
        return Err(seerr.endpoint.refused_itself(STILL_ANSWERS));
    }
    let not_reached = |why: Unshared| {
        seerr
            .endpoint
            .refused_in_parts(&[NOT_REACHED, ": ", cause(&why)])
    };
    let held = read(directory)
        .await
        .map_err(not_reached)?
        .and_then(|held| String::from_utf8(held).ok())
        .ok_or_else(|| seerr.endpoint.refused_itself(NOT_ITS_SETTINGS))?;
    let without =
        without_a_secret(&held).ok_or_else(|| seerr.endpoint.refused_itself(NOT_ITS_SETTINGS))?;
    let mode = mode(directory).ok_or_else(|| seerr.endpoint.refused_itself(NOT_AS_WRITTEN))?;
    if without == held {
        return Ok(());
    }
    written(directory, without, mode).await.map_err(not_reached)
}

/// What the settings in `directory` hold, where any are there.
async fn read(directory: &Path) -> Result<Option<Vec<u8>>, Unshared> {
    let name = SharedName::new(SETTINGS)?;
    Shared::at(directory).read(&name).await
}

/// `settings` written whole in `directory` under `mode`, in place of those there.
async fn written(directory: &Path, settings: String, mode: u32) -> Result<(), Unshared> {
    let name = SharedName::new(SETTINGS)?;
    let contents = settings.into_bytes();
    Shared::at(directory).write(&name, contents, mode).await
}

/// `settings` with the secret in them emptied and every other byte as it stands, or nothing
/// where they are not Seerr's or hold no secret.
fn without_a_secret(settings: &str) -> Option<String> {
    let fields: BTreeMap<String, &RawValue> = serde_json::from_str(settings).ok()?;
    let secret = fields.get(SECRET)?.get();
    if !secret.starts_with('"') || !fields.get(MAIN)?.get().starts_with('{') {
        return None;
    }
    let at = secret
        .as_ptr()
        .addr()
        .checked_sub(settings.as_ptr().addr())?;
    let (before, after) = (settings.get(..at)?, settings.get(at + secret.len()..)?);
    Some(format!("{before}{NONE}{after}"))
}

/// The permissions of the settings in `directory`, where a file written there in their place
/// is held by the same owner under the same ones.
fn mode(directory: &Path) -> Option<u32> {
    let within = std::fs::symlink_metadata(directory).ok()?;
    let held = std::fs::symlink_metadata(directory.join(SETTINGS)).ok()?;
    let mode = held.mode() & PERMISSIONS;
    let same = (held.uid(), held.gid()) == (within.uid(), within.gid());
    (same && mode & !WRITABLE == 0).then_some(mode)
}

#[cfg(test)]
mod tests;
