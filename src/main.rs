//! The adapter's process: read the plugin's key, then answer the core until stopped.

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;

use lemonfiber_adapter_kit::credential::Upstream;
use lemonfiber_adapter_kit::settings::{asked, Asked, Settings};
use lemonfiber_adapter_kit::web::Web;
use lemonfiber_contract::adapter::about_path;
use seerr_adapter::seerr::{listing, Seerr};

/// Where Seerr's own directory lands in the adapter's container.
const SEERR: &str = "/seerr";

/// The variable saying whether Seerr may fetch the anime list.
const ANIME_LIST: &str = "SEERR_ANIME_LIST";

#[tokio::main]
async fn main() -> ExitCode {
    let outcome = match asked(std::env::args().skip(1), seerr_adapter::adapter::ADDRESS) {
        Ok(Asked::Serve(settings)) => serve(&settings).await,
        Ok(Asked::Health(settings)) => health(&settings).await,
        Err(why) => Err(why),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("seerr-adapter: {why}");
            ExitCode::FAILURE
        }
    }
}

async fn serve(settings: &Settings) -> Result<(), String> {
    let key = lemonfiber_adapter_kit::key_in(&settings.configuration)
        .map_err(|why| format!("the plugin's key could not be read: {why}"))?;
    if key.is_empty() {
        return Err("the plugin's key is empty".to_owned());
    }
    let fetched =
        std::env::var(ANIME_LIST).is_ok_and(|held| lemonfiber_words::setting::reads_as_on(&held));
    if let Err(why) = listing::kept(Path::new(SEERR), fetched) {
        eprintln!("seerr-adapter: the list Seerr matches anime by could not be put right: {why}");
    }
    let web = Web::new().map_err(|why| format!("no HTTP client could be made: {why}"))?;
    let seerr = Seerr::new(
        Arc::new(web),
        settings.upstream.clone(),
        Arc::new(Upstream::in_directory(
            &settings.configuration,
            seerr_adapter::adapter::API_KEY,
        )),
        &settings.configuration,
        Arc::new(lemonfiber_random::Os),
    );
    let seerr = Arc::new(seerr);
    let starting = Arc::clone(&seerr);
    tokio::spawn(async move {
        if let Err(why) = starting.mended().await {
            eprintln!("seerr-adapter: a move of Seerr's owner is not put right yet: {why}");
        }
    });
    let listener = tokio::net::TcpListener::bind(&settings.listen)
        .await
        .map_err(|why| format!("{} could not be listened on: {why}", settings.listen))?;
    eprintln!("seerr-adapter: answering on {}", settings.listen);
    lemonfiber_adapter_kit::serving(seerr_adapter::adapter::kit(key, seerr), listener, stopped())
        .await
        .map_err(|why| format!("serving stopped: {why}"))
}

async fn health(settings: &Settings) -> Result<(), String> {
    let key = lemonfiber_adapter_kit::key_in(&settings.configuration)
        .map_err(|why| format!("the plugin's key could not be read: {why}"))?;
    let port = settings
        .listen
        .rsplit_once(':')
        .map(|(_, port)| port)
        .ok_or_else(|| format!("{} names no port", settings.listen))?;
    let answer = lemonfiber_adapter_kit::web::client_builder()
        .build()
        .map_err(|why| format!("no client could be built: {why}"))?
        .get(format!("http://127.0.0.1:{port}{}", about_path()))
        .bearer_auth(key)
        .timeout(std::time::Duration::from_secs(3))
        .send()
        .await
        .map_err(|why| format!("nothing answered: {why}"))?;
    if answer.status().is_success() {
        Ok(())
    } else {
        Err(format!("it answered {}", answer.status()))
    }
}

async fn stopped() {
    let interrupted = tokio::signal::ctrl_c();
    match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        Ok(mut terminated) => {
            tokio::select! {
                _ = interrupted => {}
                _ = terminated.recv() => {}
            }
        }
        Err(_) => {
            let _ = interrupted.await;
        }
    }
}
