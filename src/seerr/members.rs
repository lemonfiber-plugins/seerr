use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::Failure;
use serde::Deserialize;

use super::Seerr;

pub(super) const NOT_FOUND: u16 = 404;

pub(super) const MEMBERS: &str = "/user";

pub(super) const PERMISSIONS: &str = "settings/permissions";

const APPROVES_OWN: u64 = 2 | 128 | 256 | 512 | 32_768 | 65_536 | 131_072;

const GRANTS_APPROVAL: u64 = 128;

const ASKS_AT_ALL: u64 = 32 | 1_024 | 2_048 | 4_096 | 262_144 | 524_288;

const ADMINISTERS: u64 = 2;

/// How many accounts are read at a time.
const MEMBER_PAGE: usize = 100;

#[derive(Deserialize)]
pub(super) struct MemberResource {
    #[serde(default)]
    pub(super) id: i64,
    #[serde(default)]
    pub(super) permissions: u64,
    #[serde(rename = "plexId", default)]
    pub(super) plex_id: Option<i64>,
    #[serde(rename = "jellyfinUserId", default)]
    pub(super) media_server_id: Option<String>,
    #[serde(rename = "jellyfinUsername", default)]
    pub(super) media_server_name: Option<String>,
    #[serde(default)]
    pub(super) email: Option<String>,
}

#[derive(Deserialize)]
struct MemberPage {
    #[serde(rename = "pageInfo")]
    page_info: PageInfo,
    #[serde(default)]
    results: Vec<MemberResource>,
}

#[derive(Deserialize)]
struct PageInfo {
    #[serde(default)]
    results: usize,
}

#[derive(Deserialize)]
pub(super) struct PermissionsResource {
    #[serde(default)]
    pub(super) permissions: u64,
}

/// Every account Seerr holds, read a page at a time.
pub(super) async fn every_member(
    seerr: &Seerr,
    whenever: &str,
) -> Result<Vec<MemberResource>, Failure> {
    let mut held = Vec::new();
    let mut skip = 0;
    loop {
        let path = format!("{MEMBERS}?take={MEMBER_PAGE}&skip={skip}&sort=created");
        let response = seerr.send(Method::Get, &path, None).await?;
        let page: MemberPage = seerr.endpoint.decode(&response, whenever)?;
        let on_this_page = page.results.len();
        held.extend(page.results);
        skip += MEMBER_PAGE;
        if on_this_page < MEMBER_PAGE || skip >= page.page_info.results {
            return Ok(held);
        }
    }
}

/// The bits of `permissions` that approve what is asked.
#[must_use]
pub(super) const fn approval(permissions: u64) -> u64 {
    permissions & APPROVES_OWN
}

/// Whether `permissions` administer Seerr.
#[must_use]
pub(super) const fn administers(permissions: u64) -> bool {
    permissions & ADMINISTERS != 0
}

#[must_use]
pub(super) const fn approves_own(permissions: u64) -> bool {
    permissions & APPROVES_OWN != 0
}

#[must_use]
pub(super) const fn without_approval(permissions: u64) -> u64 {
    permissions & !APPROVES_OWN
}

#[must_use]
pub(super) const fn with_approval(permissions: u64) -> u64 {
    permissions | GRANTS_APPROVAL
}

/// The bits of `permissions` an ordinary member holds of what they may ask for: every way of
/// asking, and what is approved without anybody seeing it.
#[must_use]
pub(super) const fn ordinary(permissions: u64) -> u64 {
    permissions & (ASKS_AT_ALL | (APPROVES_OWN & !ADMINISTERS))
}

#[must_use]
pub(super) const fn without_asking(permissions: u64) -> (u64, u64) {
    if administers(permissions) {
        return (permissions, 0);
    }
    (permissions & !ASKS_AT_ALL, permissions & ASKS_AT_ALL)
}

#[must_use]
pub(super) const fn with_asking(permissions: u64, taken: u64) -> u64 {
    permissions | taken
}

#[cfg(test)]
mod tests;
