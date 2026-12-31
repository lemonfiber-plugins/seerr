//! What this adapter says it is, and the kit that serves its contract.

use std::sync::Arc;

use lemonfiber_adapter_kit::{Kit, Readiness};
use lemonfiber_contract::adapter::{About, Release, Statement};
use lemonfiber_contract::capabilities::request;
use lemonfiber_contract::Spoken;

use crate::seerr::Seerr;

/// Where Seerr answers, by its service id and the port it listens on.
pub const ADDRESS: &str = "http://seerr:5055";

/// The part of `upstream.json` holding the key Seerr answers its API to.
pub const API_KEY: &str = "api_key";

/// Where this adapter finds Seerr's own configuration directory.
pub const SHARED: &str = "/seerr";

/// The upstream this adapter fronts, as its project names itself.
pub const UPSTREAM: &str = "Seerr";

/// The minor of `request.intake` this adapter answers every operation of.
pub const INTAKE_MINOR: u32 = 4;

include!(concat!(env!("OUT_DIR"), "/fronted.rs"));

/// Each contract this adapter speaks, offering every operation of it.
const SPEAKS: &[Spoken] = &[request::intake::speaking(INTAKE_MINOR)];

/// What this adapter states of itself: what it speaks and offers, and the release it supports.
fn statement() -> Statement {
    Statement {
        speaks: SPEAKS,
        upstream: UPSTREAM.to_owned(),
        releases: vec![Release {
            version: RELEASE.to_owned(),
            digest: DIGEST.to_owned(),
        }],
    }
}

/// What this adapter says it is.
#[must_use]
pub fn about() -> About {
    statement().about()
}

/// The contract, served from `seerr` under `key`, ready while Seerr answers.
#[must_use]
pub fn kit(key: String, seerr: Arc<Seerr>) -> Kit {
    let asked = Arc::clone(&seerr);
    let ready: Readiness = Arc::new(move || {
        let asked = Arc::clone(&asked);
        Box::pin(async move { asked.answers().await })
    });
    Kit::new(key, statement())
        .ready_when(ready)
        .serving(request::intake::served(seerr))
}

#[cfg(test)]
mod tests;
