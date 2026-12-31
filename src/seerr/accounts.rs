//! The media server's own accounts, as Seerr reads them there with its key.

use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::Failure;
use serde::Deserialize;

use super::Seerr;

const ACCOUNTS: &str = "/settings/jellyfin/users";

/// One account on the media server Seerr reaches.
#[derive(Deserialize)]
pub(super) struct There {
    /// Its id there.
    pub(super) id: String,
    /// Its name there.
    pub(super) username: String,
}

/// Every account on the media server Seerr reaches, refused where it reads none: a media
/// server holds its administrator at least.
pub(super) async fn there(seerr: &Seerr) -> Result<Vec<There>, Failure> {
    let response = seerr.send(Method::Get, ACCOUNTS, None).await?;
    let there: Vec<There> = seerr.endpoint.decode(
        &response,
        "the media server's accounts could not be read through Seerr",
    )?;
    if there.is_empty() {
        return Err(seerr
            .endpoint
            .refused_itself("Seerr read no account at all on its media server"));
    }
    Ok(there)
}

/// Whether `there` holds the account `id`.
pub(super) fn holds(there: &[There], id: &str) -> bool {
    there.iter().any(|one| same_id(&one.id, id))
}

/// Whether two ids name one account, however each is spelled.
pub(super) fn same_id(one: &str, other: &str) -> bool {
    let digits = |id: &str| {
        id.chars()
            .filter(|digit| *digit != '-')
            .map(|digit| digit.to_ascii_lowercase())
            .collect::<String>()
    };
    digits(one) == digits(other)
}

/// Whether two names are one, as a media server and Seerr both read them.
pub(super) fn same_name(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}
