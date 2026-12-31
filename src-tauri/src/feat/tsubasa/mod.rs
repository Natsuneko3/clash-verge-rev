mod config;
mod process;
mod relay;

use crate::{
    config::{Config, IVerge},
    core::{
        CoreManager,
        handle::Handle,
        notify::{Refresh, announce},
    },
    utils::{dirs, help},
};
use anyhow::{Result, ensure};
use clash_verge_logging::{Type, logging};
use config::{Endpoint, Paths};
use parking_lot::RwLock;
use process::Session;
use serde_yaml_ng::Mapping;
use std::{path::PathBuf, time::Duration};
use tokio::sync::{Mutex, oneshot};

static ENDPOINT: RwLock<Option<Endpoint>> = RwLock::new(None);
static CONTROL: Mutex<Option<oneshot::Sender<()>>> = Mutex::const_new(None);
static PHASE: RwLock<Phase> = RwLock::new(Phase::Off);

#[derive(Clone, Copy, PartialEq, serde::Serialize, specta::Type)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Off,
    Starting,
    Ready,
    Stopping,
    Failed,
}

#[derive(serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TsubasaStatus {
    phase: Phase,
    client: Option<String>,
    config: Option<String>,
    reduced_transparency: bool,
}

fn file() -> Result<PathBuf> {
    Ok(dirs::app_home_dir()?.join("tsubasa-paths.yaml"))
}

fn paths() -> Result<Paths> {
    let file = file()?;
    if file.try_exists()? {
        Ok(serde_yaml_ng::from_reader(std::fs::File::open(file)?)?)
    } else {
        Paths::defaults()
    }
}

pub fn status() -> Result<TsubasaStatus> {
    let paths = paths()?;
    let label = |p: PathBuf| {
        p.is_file()
            .then(|| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .flatten()
    };
    #[cfg(target_os = "macos")]
    let reduced_transparency =
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency();
    #[cfg(not(target_os = "macos"))]
    let reduced_transparency = false;
    Ok(TsubasaStatus {
        phase: *PHASE.read(),
        client: label(paths.client),
        config: label(paths.config),
        reduced_transparency,
    })
}

pub async fn choose(client: bool) -> Result<()> {
    use tauri_plugin_dialog::DialogExt as _;
    let dialog = Handle::app_handle().dialog().file();
    let dialog = if client {
        dialog.set_title("Yamabiko")
    } else {
        dialog.add_filter("Tsubasa JSON", &["json"])
    };
    let (send, recv) = oneshot::channel();
    dialog.pick_file(move |picked| {
        let _ = send.send(picked);
    });
    if let Some(path) = recv.await? {
        let path = path.into_path()?;
        let _lock = CONTROL.lock().await;
        ensure!(matches!(*PHASE.read(), Phase::Off | Phase::Failed), "busy");
        let mut paths = paths()?;
        if client {
            paths.client = path;
            paths.validate_client()?;
        } else {
            config::Client::read(&path)?;
            paths.config = path;
        }
        help::save_yaml(&file()?, &paths, None).await?;
    }
    Ok(())
}

pub fn apply(config: &mut Mapping) {
    if let Some(endpoint) = ENDPOINT.read().as_ref() {
        endpoint.inject(config);
    }
}

async fn refresh(endpoint: Option<Endpoint>) -> bool {
    let _lock = Config::lock_config_write().await;
    if endpoint.is_some() && (*PHASE.read() != Phase::Starting || Handle::global().is_exiting()) {
        return false;
    }
    *ENDPOINT.write() = endpoint.clone();
    if CoreManager::global()
        .update_config_forced()
        .await
        .is_ok_and(|outcome| outcome.is_valid())
    {
        announce(Refresh::Clash);
        if let Some(endpoint) = endpoint {
            return Config::runtime()
                .await
                .data_arc()
                .config
                .as_ref()
                .is_some_and(|cfg| endpoint.installed(cfg));
        }
        true
    } else {
        false
    }
}

async fn persist(enabled: bool) -> Result<()> {
    if Config::verge().await.data_arc().enable_tsubasa.unwrap_or_default() == enabled {
        return Ok(());
    }
    super::apply_verge_patch(
        &IVerge {
            enable_tsubasa: Some(enabled),
            ..IVerge::default()
        },
        false,
    )
    .await
}

pub(crate) async fn restore() {
    let mut control = CONTROL.lock().await;
    if Config::verge().await.data_arc().enable_tsubasa == Some(true)
        && *PHASE.read() == Phase::Off
        && !Handle::global().is_exiting()
    {
        start(&mut control);
    }
}

pub async fn toggle(enabled: bool) -> Result<()> {
    let mut control = CONTROL.lock().await;
    if enabled {
        ensure!(
            *PHASE.read() != Phase::Stopping && !Handle::global().is_exiting(),
            "busy"
        );
        start(&mut control);
    } else {
        persist(false).await?;
        if let Some(cancel) = control.take() {
            *PHASE.write() = Phase::Stopping;
            let _ = cancel.send(());
        } else if *PHASE.read() == Phase::Failed {
            *PHASE.write() = Phase::Off;
        }
    }
    Ok(())
}

fn start(control: &mut Option<oneshot::Sender<()>>) {
    if control.is_some() {
        return;
    }
    let (send, recv) = oneshot::channel();
    *PHASE.write() = Phase::Starting;
    *control = Some(send);
    tokio::spawn(supervise(recv));
}

async fn launch(paths: Result<Paths>) -> Result<Session, &'static str> {
    let paths = paths.map_err(|_| "cannot load path settings")?;
    if !paths.config.is_file() {
        return Err("missing client configuration");
    }
    paths
        .validate_client()
        .map_err(|_| "missing or invalid yamabiko executable")?;
    Session::start(&paths).await.map_err(|error| {
        if error.is::<tokio::time::error::Elapsed>() {
            "yamabiko startup or SOCKS handshake timed out"
        } else {
            "invalid configuration, relay unavailable or yamabiko startup failed"
        }
    })
}

async fn activate(endpoint: Endpoint) -> bool {
    if !refresh(Some(endpoint)).await {
        if *PHASE.read() == Phase::Starting && !Handle::global().is_exiting() {
            logging!(warn, Type::Core, "Tsubasa: reload failed or no eligible proxy groups");
        }
        return false;
    }
    let control = CONTROL.lock().await;
    if control.is_none() || Handle::global().is_exiting() {
        return false;
    }
    if persist(true).await.is_err() {
        logging!(warn, Type::Config, "Tsubasa: failed to save startup preference");
        return false;
    }
    *PHASE.write() = Phase::Ready;
    drop(control);
    true
}

async fn supervise(mut cancel: oneshot::Receiver<()>) {
    let session = tokio::select! {
        biased;
        _ = &mut cancel => None,
        result = launch(paths()) => match result {
            Ok(session) => Some(session),
            Err(reason) => {
                logging!(warn, Type::Core, "Tsubasa: {reason}, keeping base VPN");
                None
            }
        },
    };
    if let Some(mut live) = session {
        if activate(live.endpoint.clone()).await {
            loop {
                tokio::select! {
                    _ = &mut cancel => break,
                    _ = tokio::time::sleep(Duration::from_secs(3)) => {
                        if Handle::global().is_exiting() || !live.healthy().await { break; }
                    },
                }
            }
        }
        *PHASE.write() = Phase::Stopping;
        let injected = ENDPOINT.write().take().is_some();
        live.stop().await;
        while injected && !Handle::global().is_exiting() && !refresh(None).await {
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }
    let mut control = CONTROL.lock().await;
    *PHASE.write() = if control.take().is_some() {
        Phase::Failed
    } else {
        Phase::Off
    };
}

pub fn shutdown() {
    if let Ok(mut control) = CONTROL.try_lock()
        && let Some(stop) = control.take()
    {
        let _ = stop.send(());
    }
}

#[cfg(test)]
mod tests;
