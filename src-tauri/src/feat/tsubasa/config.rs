use anyhow::{Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::{Mapping, Value};
use std::{
    io::Read as _,
    net::{Ipv4Addr, SocketAddrV4},
    path::{Path, PathBuf},
};

pub(super) const NODE: &str = "Tsubasa · 本机东京";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(super) struct Client {
    password: String,
    mode: String,
    server: String,
    socks_listen: String,
    tun_addr: String,
    transport: String,
    paths: u8,
    mtu: u16,
    tun_mtu: u16,
    conn_window: String,
    keepalive: String,
    calibrate: bool,
    pmtu: bool,
    reorder: bool,
    fec: Fec,
    streams: Streams,
    #[serde(default, skip_serializing)]
    pub targets: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fec {
    enabled: bool,
    r#gen: u16,
    min: u16,
    target: f64,
    harq: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Streams {
    tcp: bool,
    udp: bool,
}

impl Client {
    pub fn read(path: &Path) -> Result<Self> {
        #[cfg(unix)]
        let file = {
            use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
            let f = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(path)?;
            let info = f.metadata()?;
            ensure!(
                info.uid() == unsafe { libc::geteuid() } && info.mode() & 0o777 == 0o600,
                "permissions"
            );
            f
        };
        #[cfg(windows)]
        let file = crate::core::owner_identity::open_private_current_user_file(path)?;
        let meta = file.metadata()?;
        ensure!(meta.is_file() && meta.len() <= 65536, "file");
        let client: Self = serde_json::from_reader(file.take(65537)).map_err(|_| anyhow!("invalid config"))?;
        client.remote()?;
        Ok(client)
    }

    pub fn remote(&self) -> Result<SocketAddrV4> {
        let remote: SocketAddrV4 = self.server.parse().map_err(|_| anyhow!("server"))?;
        let ip = remote.ip();
        ensure!(
            self.mode == "proxy"
                && self.transport == "udp"
                && !self.password.is_empty()
                && self.streams.tcp
                && (1..=16).contains(&self.paths),
            "mode"
        );
        ensure!(
            remote.port() != 0 && !ip.is_loopback() && !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast(),
            "address"
        );
        Ok(remote)
    }

    pub fn render(&mut self, relay: u16, socks: u16) -> Result<String> {
        self.server = SocketAddrV4::new(Ipv4Addr::LOCALHOST, relay).to_string();
        self.socks_listen = SocketAddrV4::new(Ipv4Addr::LOCALHOST, socks).to_string();
        toml::to_string(self).map_err(|_| anyhow!("format"))
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Paths {
    pub client: PathBuf,
    pub config: PathBuf,
}

impl Paths {
    pub fn validate_client(&self) -> Result<()> {
        let path = &self.client;
        ensure!(path.is_absolute() && path.is_file(), "client");
        #[cfg(windows)]
        ensure!(
            path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
            "client"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            let mode = path.metadata()?.mode();
            ensure!(mode & 0o111 != 0 && mode & 0o002 == 0, "client");
        }
        Ok(())
    }

    pub fn defaults() -> Result<Self> {
        let base = dirs::home_dir()
            .ok_or_else(|| anyhow!("home"))?
            .join(".config/tsubasa-jp");
        Ok(Self {
            client: base.join(if cfg!(windows) { "yamabiko.exe" } else { "yamabiko" }),
            config: base.join(if cfg!(windows) { "win.json" } else { "mac.json" }),
        })
    }
}

#[derive(Clone)]
pub(super) struct Endpoint {
    pub port: u16,
    pub targets: Vec<String>,
}

impl Endpoint {
    pub fn installed(&self, config: &Mapping) -> bool {
        config.get("proxies").and_then(Value::as_sequence).is_some_and(|nodes| {
            nodes
                .iter()
                .any(|node| is_reserved(node) && node.get("port").and_then(Value::as_u64) == Some(u64::from(self.port)))
        })
    }

    pub fn inject(&self, config: &mut Mapping) -> bool {
        if let Some(proxies) = config.get("proxies")
            && proxies.as_sequence().is_none_or(|nodes| nodes.iter().any(is_reserved))
        {
            return false;
        }
        let Some(mut groups) = config.get("proxy-groups").and_then(Value::as_sequence).cloned() else {
            return false;
        };
        if groups.iter().any(is_reserved) {
            return false;
        }
        let mut added = false;
        for group in groups.iter_mut() {
            let Some(name) = group.get("name").and_then(Value::as_str) else {
                continue;
            };
            if !matches!(name, "NekoVPS" | "日港VPN")
                || (!self.targets.is_empty() && !self.targets.iter().any(|t| t == name))
                || group.get("hidden").and_then(Value::as_bool) == Some(true)
                || !matches!(
                    group.get("type").and_then(Value::as_str),
                    Some("url-test" | "fallback" | "select")
                )
            {
                continue;
            }
            if let Some(group) = group.as_mapping_mut()
                && let Some(members) = group
                    .entry(Value::from("proxies"))
                    .or_insert_with(|| Value::Sequence(vec![]))
                    .as_sequence_mut()
            {
                if !members.iter().any(|v| v.as_str() == Some(NODE)) {
                    members.push(Value::from(NODE));
                }
                added = true;
            }
        }
        if added {
            let Some(originals) = config
                .entry(Value::from("proxies"))
                .or_insert_with(|| Value::Sequence(vec![]))
                .as_sequence_mut()
            else {
                return false;
            };
            crate::enhance::proxy_chain::isolate_generated(originals, &mut groups, NODE);
            originals.push(Value::Mapping(Mapping::from_iter([
                (Value::from("name"), Value::from(NODE)),
                (Value::from("type"), Value::from("socks5")),
                (Value::from("server"), Value::from("127.0.0.1")),
                (Value::from("port"), Value::from(self.port)),
                (Value::from("udp"), Value::from(true)),
            ])));
            config.insert(Value::from("proxy-groups"), Value::Sequence(groups));
        }
        added
    }
}
fn is_reserved(v: &Value) -> bool {
    v.get("name").and_then(Value::as_str) == Some(NODE)
}
