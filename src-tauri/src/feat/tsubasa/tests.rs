use super::config::{Client, Endpoint, NODE};
#[cfg(target_os = "macos")]
use super::{config::Paths, process::Session};
use anyhow::Result;
use serde_yaml_ng::Mapping;

fn baseline() -> Result<Mapping> {
    Ok(serde_yaml_ng::from_str(
        r"
proxies: [{name: a}, {name: b}, {name: c}, {name: d}, {name: e}]
proxy-groups:
 - {name: NekoVPS, type: url-test, interval: 180, proxies: [a,b,c,d,e]}
 - {name: 日港VPN, type: fallback, proxies: [d,e]}
 - {name: private, hidden: true, type: url-test, proxies: [a]}
 - {name: 美国AI专用, type: select, proxies: [b]}
",
    )?)
}

#[test]
fn proxy_only_and_loopback_only() -> Result<()> {
    let mut client: Client = serde_json::from_value(serde_json::json!({
        "server":"192.0.2.1:1234","password":"synthetic\"quoted","mode":"proxy","socks-listen":"0.0.0.0:9999",
        "tun-addr":"192.0.2.2/24","transport":"udp","paths":2,"mtu":1280,"tun-mtu":1280,"conn-window":"1M",
        "keepalive":"3s","calibrate":false,"pmtu":false,"reorder":true,
        "fec":{"enabled":true,"gen":3,"min":1,"target":0.1,"harq":true},"streams":{"tcp":true,"udp":true},"targets":["other"]
    }))?;
    client.remote()?;
    let text = client.render(2222, 3333)?;
    let value: toml::Value = toml::from_str(&text)?;
    assert_eq!(value["server"].as_str(), Some("127.0.0.1:2222"));
    assert_eq!(value["socks-listen"].as_str(), Some("127.0.0.1:3333"));
    assert_eq!(value["fec"]["gen"].as_integer(), Some(3));
    assert_eq!(value["password"].as_str(), Some("synthetic\"quoted"));
    assert!(value.get("targets").is_none());
    assert!(client.remote().is_err());
    Ok(())
}

#[test]
fn only_extend_existing_visible_groups_once() -> Result<()> {
    let original = baseline()?;
    let mut runtime = original.clone();
    let endpoint = Endpoint {
        port: 12345,
        targets: vec![],
    };
    assert!(!endpoint.installed(&runtime));
    assert!(endpoint.inject(&mut runtime));
    assert!(endpoint.installed(&runtime));
    assert!(
        !Endpoint {
            port: 12346,
            targets: vec![]
        }
        .installed(&runtime)
    );
    assert!(!endpoint.inject(&mut runtime));
    assert_eq!(runtime["proxies"].as_sequence().map(Vec::len), Some(6));
    assert_eq!(runtime["proxy-groups"][0]["proxies"][5].as_str(), Some(NODE));
    assert_eq!(runtime["proxy-groups"][0]["interval"].as_u64(), Some(180));
    assert_eq!(runtime["proxy-groups"][1]["proxies"][2].as_str(), Some(NODE));
    assert_eq!(runtime["proxy-groups"][2], original["proxy-groups"][2]);
    let mut rebuilt = original.clone();
    super::apply(&mut rebuilt);
    assert_eq!(rebuilt, original);
    assert!(
        !Endpoint {
            port: 12345,
            targets: vec!["private".into(), "absent".into()]
        }
        .inject(&mut rebuilt)
    );
    assert_eq!(rebuilt, original);
    assert!(
        Endpoint {
            port: 12345,
            targets: vec!["日港VPN".into(), "美国AI专用".into()]
        }
        .inject(&mut rebuilt)
    );
    assert_eq!(rebuilt["proxy-groups"][1]["proxies"][2].as_str(), Some(NODE));
    assert_eq!(rebuilt["proxy-groups"][3], original["proxy-groups"][3]);
    assert_eq!(runtime["proxy-groups"][3], original["proxy-groups"][3]);
    Ok(())
}

#[cfg(target_os = "macos")]
#[tokio::test]
#[ignore = "requires an authorized Tokyo account and live network"]
async fn isolated_tokyo() -> Result<()> {
    let mut session = Session::start(&Paths::defaults()?).await?;
    let port = session.endpoint.port;
    let healthy = session.healthy().await;
    let dir = tempfile::tempdir()?;
    let controller = std::net::TcpListener::bind(("127.0.0.1", 0))?.local_addr()?;
    let token = nanoid::nanoid!();
    let path = dir.path().join("config.yaml");
    let original = serde_json::json!({
        "external-controller":controller.to_string(),
        "secret":token,
        "allow-lan":false,
        "dns":{"enable":false},
        "tun":{"enable":false},
        "proxies":(1..=5).map(|n|serde_json::json!({"name":format!("base-{n}"),"type":"socks5","server":"127.0.0.1","port":1})).collect::<Vec<_>>(),
        "proxy-groups":(["NekoVPS","日港VPN","private"]).map(|name|serde_json::json!({"name":name,"type":"url-test","interval":300,"hidden":name=="private","lazy":true,"proxies":["base-1","base-2","base-3","base-4","base-5"],"url":"https://www.cloudflare.com/cdn-cgi/trace"})),
        "rules":["MATCH,NekoVPS"]
    });
    let baseline: Mapping = serde_yaml_ng::from_str(&original.to_string())?;
    let mut runtime = baseline.clone();
    let injected = session.endpoint.inject(&mut runtime);
    let binary = std::env::var_os("MIHOMO_TEST_BIN").map_or_else(
        || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sidecar/verge-mihomo-aarch64-apple-darwin"),
        std::path::PathBuf::from,
    );
    std::fs::write(&path, original.to_string())?;
    let mut core = tokio::process::Command::new(binary)
        .arg("-d")
        .arg(dir.path())
        .kill_on_drop(true)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let api = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()?;
    let proxies = || {
        api.get(format!("http://{controller}/proxies"))
            .bearer_auth(&token)
            .send()
    };
    for _ in 0..50 {
        if proxies().await.is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let reload = |config: String| {
        api.put(format!("http://{controller}/configs?force=true"))
            .bearer_auth(&token)
            .json(&serde_json::json!({"payload":config}))
            .send()
    };
    let before = proxies().await?.error_for_status()?.json::<serde_json::Value>().await?;
    assert!(before["proxies"].get(NODE).is_none());
    reload(serde_yaml_ng::to_string(&runtime)?).await?.error_for_status()?;
    let active = proxies().await?.error_for_status()?.json::<serde_json::Value>().await?;
    for name in ["NekoVPS", "日港VPN"] {
        assert_eq!(active["proxies"][name]["all"][5], NODE);
    }
    assert_eq!(active["proxies"]["private"]["all"], before["proxies"]["private"]["all"]);
    let delay = api
        .get(format!("http://{controller}/proxies/{NODE}/delay"))
        .query(&[("timeout", "4500"), ("url", "https://www.cloudflare.com/cdn-cgi/trace")])
        .bearer_auth(&token)
        .send()
        .await?
        .error_for_status()?
        .json::<serde_json::Value>()
        .await?;
    assert!(delay["delay"].as_u64().is_some_and(|v| v > 0));
    let result = tokio::process::Command::new("/usr/bin/curl")
        .args([
            "-q",
            "--silent",
            "--fail",
            "--max-time",
            "18",
            "--noproxy",
            "",
            "--proxy",
            &format!("socks5h://127.0.0.1:{port}"),
            "https://www.cloudflare.com/cdn-cgi/trace",
        ])
        .output()
        .await;
    session.stop().await;
    assert!(tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err());
    assert!(healthy && injected);
    assert_eq!(runtime["proxy-groups"][0]["proxies"][5].as_str(), Some(NODE));
    let mut rebuilt = baseline.clone();
    super::apply(&mut rebuilt);
    assert_eq!(rebuilt, baseline);
    reload(serde_yaml_ng::to_string(&rebuilt)?).await?.error_for_status()?;
    let after = proxies().await?.error_for_status()?.json::<serde_json::Value>().await?;
    assert!(after["proxies"].get(NODE).is_none());
    assert_eq!(after["proxies"]["NekoVPS"]["all"], before["proxies"]["NekoVPS"]["all"]);
    core.kill().await?;
    println!("Mihomo live reload 5 -> 6 -> 5; both url-test groups, delay and hidden group verified");
    let result = result?;
    assert!(result.status.success());
    let trace = String::from_utf8_lossy(&result.stdout);
    let nrt = trace.lines().any(|line| line == "colo=NRT");
    assert!(nrt, "expected Tokyo NRT");
    println!("SOCKS5, HTTPS NRT, injection, removal and listener shutdown passed");
    Ok(())
}

#[cfg(unix)]
#[test]
fn config_rejects_shared_or_linked_files() -> Result<()> {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("test.json");
    std::fs::write(&path, "{}")?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))?;
    assert!(Client::read(&path).is_err_and(|e| e.to_string() == "permissions"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    assert!(Client::read(&path).is_err_and(|e| e.to_string() == "invalid config"));
    let link = dir.path().join("link.json");
    symlink(path, &link)?;
    assert!(Client::read(&link).is_err_and(|e| e.to_string() != "invalid config"));
    Ok(())
}

#[test]
fn startup_preference_defaults_off_and_survives_yaml_patches() -> Result<()> {
    use crate::config::IVerge;
    let mut verge: IVerge = serde_yaml_ng::from_str("{}")?;
    assert!(!verge.enable_tsubasa.unwrap_or_default());
    for enabled in [true, false] {
        verge.patch_config(&IVerge {
            enable_tsubasa: Some(enabled),
            ..IVerge::default()
        });
        verge.patch_config(&IVerge::default());
        verge = serde_yaml_ng::from_str(&serde_yaml_ng::to_string(&verge)?)?;
        assert_eq!(verge.enable_tsubasa, Some(enabled));
    }
    Ok(())
}

#[tokio::test]
async fn missing_files_abort_before_reloading_core() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let paths = super::Paths {
        config: dir.path().join("client.json"),
        client: dir.path().join("yamabiko.exe"),
    };
    assert_eq!(
        super::launch(Ok(paths.clone())).await.err(),
        Some("missing client configuration")
    );
    std::fs::write(&paths.config, "{}")?;
    assert_eq!(
        super::launch(Ok(paths)).await.err(),
        Some("missing or invalid yamabiko executable")
    );
    Ok(())
}

#[test]
fn repeated_start_preserves_the_original_cancel_channel() -> Result<()> {
    let (send, mut recv) = tokio::sync::oneshot::channel();
    let mut control = Some(send);
    super::start(&mut control);
    assert!(control.is_some_and(|cancel| cancel.send(()).is_ok()));
    recv.try_recv()?;
    Ok(())
}
