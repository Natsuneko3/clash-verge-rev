mod mrs;

use crate::{
    config::Config,
    core::{handle::Handle, service},
    utils::dirs,
};
use anyhow::Result;
use serde_yaml_ng::Mapping;
use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
};
use tauri_plugin_mihomo::models::{ClashMode, Proxy, Rule, RuleProviders};

#[derive(Default, serde::Serialize, specta::Type)]
pub struct SiteRoute {
    mode: String,
    rule: String,
    payload: String,
    uncertain: Vec<String>,
    chain: Vec<String>,
    resolved: bool,
    delay: Option<u16>,
    hidden: bool,
}

pub async fn lookup(host: String) -> Result<SiteRoute> {
    let core = Handle::mihomo();
    let mode = core.get_base_config().await?.mode;
    let mut route = match mode {
        ClashMode::Direct | ClashMode::Global => fixed_route(&mode),
        ClashMode::Rule => {
            let (rules, providers) = tokio::join!(core.get_rules(), core.get_rule_providers());
            let rules = rules?.rules;
            let runtime = Config::runtime().await.data_arc();
            tokio::task::spawn_blocking(move || {
                let sets = runtime
                    .config
                    .as_ref()
                    .and_then(|c| c.get("rule-providers"))
                    .and_then(|v| v.as_mapping());
                evaluate(&host, &rules, |name| {
                    provider(&host, name, sets?, providers.as_ref().ok()?)
                })
            })
            .await?
        }
    };

    if mode != ClashMode::Direct {
        resolve(&mut route, &core.get_proxies().await?.proxies);
    }
    Ok(route)
}

fn fixed_route(mode: &ClashMode) -> SiteRoute {
    let direct = *mode == ClashMode::Direct;
    let name = if direct { "direct" } else { "global" };
    SiteRoute {
        mode: name.into(),
        chain: vec![name.to_uppercase()],
        resolved: direct,
        ..SiteRoute::default()
    }
}

fn provider(host: &str, name: &str, sets: &Mapping, live: &RuleProviders) -> Option<bool> {
    let meta = live.providers.get(name)?;
    let set = sets.get(name)?.as_mapping()?;
    let ip = host.parse::<IpAddr>().ok();
    match meta.behavior.as_str() {
        "Domain" if ip.is_some() => return Some(false),
        "IPCIDR" if ip.is_none() => return None,
        "Domain" | "IPCIDR" => {}
        _ => return None,
    }
    if meta.format.as_str() != "MrsRule" {
        return None;
    }
    if service::active_service_supports_runtime_file_read() && set.get("type")?.as_str()? == "http" {
        let bytes = tokio::runtime::Handle::current()
            .block_on(service::read_rule_cache(name))
            .ok()?;
        return mrs::matches(&bytes[..], host, ip, meta.rule_count);
    }
    let home = dirs::app_home_dir().ok()?.canonicalize().ok()?;
    let file = home.join(set.get("path")?.as_str()?).canonicalize().ok()?;
    let relative = file.strip_prefix(&home).ok()?;
    if !(relative.starts_with("ruleset") || relative.starts_with("providers")) || !file.is_file() {
        return None;
    }
    mrs::matches(std::fs::File::open(file).ok()?, host, ip, meta.rule_count)
}

fn evaluate(host: &str, rules: &[Rule], mut provider: impl FnMut(&str) -> Option<bool>) -> SiteRoute {
    let mut route = SiteRoute {
        mode: "rule".into(),
        ..SiteRoute::default()
    };
    let ip = host.parse::<IpAddr>().ok();
    for rule in rules {
        if rule.extra.get("extra").is_some_and(|x| x["disabled"] == true) {
            continue;
        }
        let pattern = rule.payload.as_str();
        let kind = rule.rule_type.as_str();
        let hit = match kind {
            "Domain" | "DomainSuffix" | "DomainKeyword" | "DomainRegex" if ip.is_some() => Some(false),
            "Domain" => Some(host.eq_ignore_ascii_case(pattern)),
            "DomainSuffix" => Some(host == pattern || host.strip_suffix(pattern).is_some_and(|s| s.ends_with('.'))),
            "DomainKeyword" => Some(host.contains(pattern)),
            "DomainRegex" => regex::Regex::new(pattern).ok().map(|re| re.is_match(host)),
            "IPCIDR" => ip
                .zip(pattern.parse::<ipnet::IpNet>().ok())
                .map(|(ip, net)| net.contains(&ip)),
            "RuleSet" => provider(pattern),
            "Match" => Some(true),
            _ => None,
        };
        match hit {
            Some(false) => {}
            Some(true) if rule.proxy != "PASS" => {
                route.rule = kind.to_owned();
                route.payload = pattern.to_owned();
                route.chain.push(rule.proxy.clone());
                break;
            }
            _ => {
                if !route.uncertain.iter().any(|s| s == kind) {
                    route.uncertain.push(kind.to_owned())
                }
            }
        }
    }
    route
}

fn resolve(route: &mut SiteRoute, proxies: &HashMap<String, Proxy>) {
    let mut seen = HashSet::new();
    while let Some(name) = route.chain.last() {
        if matches!(name.as_str(), "DIRECT" | "REJECT" | "REJECT-DROP") {
            route.resolved = true;
            break;
        }
        let Some(proxy) = proxies.get(name) else { break };
        route.hidden |= proxy.hidden == Some(true);
        if proxy.all.is_none() && proxy.now.is_none() {
            route.resolved = true;
            route.delay = proxy.history.last().map(|h| h.delay).filter(|d| *d > 0);
            break;
        }
        seen.insert(name.clone());
        let Some(next) = proxy.now.as_ref().filter(|n| !n.is_empty() && !seen.contains(*n)) else {
            break;
        };
        if proxy.proxy_type.as_str() == "LoadBalance" {
            break;
        }
        route.chain.push(next.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_rules_preserve_unknown_context_and_skip_disabled_rules() -> Result<()> {
        let rules: Vec<Rule> = serde_yaml_ng::from_str(
            "
- { type: Domain, payload: api.example, proxy: disabled, extra: {disabled: true} }
- { type: ProcessName, payload: app, proxy: process }
- { type: Domain, payload: api.example, proxy: exact }
- { type: DomainSuffix, payload: example, proxy: suffix }
- { type: DomainKeyword, payload: key, proxy: keyword }
- { type: DomainRegex, payload: '^cdn[0-9]+[.]test$', proxy: regex }
- { type: RuleSet, payload: test, proxy: set }
- { type: IPCIDR, payload: 192.0.2.0/24, proxy: ip }
- { type: IPCIDR, payload: '2001:db8::/32', proxy: ipv6 }
- { type: Match, proxy: DIRECT }
",
        )?;
        for (host, target) in [
            ("api.example", "exact"),
            ("a.example", "suffix"),
            ("example", "suffix"),
            ("key.test", "keyword"),
            ("cdn42.test", "regex"),
            ("other.test", "set"),
            ("notexample", "DIRECT"),
            ("192.0.2.42", "ip"),
            ("2001:db8::4", "ipv6"),
        ] {
            let answer = evaluate(host, &rules, |name| Some(name == "test" && host == "other.test"));
            assert_eq!(answer.chain, [target]);
            assert!(answer.uncertain.contains(&"ProcessName".to_owned()));
        }
        let unknown = evaluate("other.test", &rules, |_| None);
        assert_eq!(unknown.uncertain, ["ProcessName", "RuleSet", "IPCIDR"]);
        Ok(())
    }

    #[test]
    fn mode_and_hidden_chain_preserve_live_selection_and_stop_cycles() -> Result<()> {
        let direct = fixed_route(&ClashMode::Direct);
        assert!(direct.resolved);
        assert_eq!(direct.chain, ["DIRECT"]);
        let mut proxies: HashMap<String, Proxy> = serde_yaml_ng::from_str(
            "
GLOBAL: { now: private }
private: { now: auto, hidden: true }
auto: { now: node }
node: { history: [{ time: now, delay: 25 }] }
",
        )?;
        let mut route = fixed_route(&ClashMode::Global);
        resolve(&mut route, &proxies);
        assert_eq!(route.chain, ["GLOBAL", "private", "auto", "node"]);
        assert!(route.resolved && route.hidden);
        assert_eq!(route.delay, Some(25));
        proxies.entry("auto".into()).or_default().now = Some("private".into());
        let mut cycle = fixed_route(&ClashMode::Global);
        resolve(&mut cycle, &proxies);
        assert_eq!(cycle.chain, ["GLOBAL", "private", "auto"]);
        assert!(!cycle.resolved);
        Ok(())
    }
}
