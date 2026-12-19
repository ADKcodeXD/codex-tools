//! A group owns one local HTTP/mixed inbound. V2Ray routes that inbound to a fixed outbound.
use crate::models::{AccountsStore, AppSettings};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, net::IpAddr, time::Duration};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccountEnvironment {
    pub id: String,
    pub name: String,
    pub port: u16,
    #[serde(default)]
    pub remark: String,
    pub exit_ip: Option<IpAddr>,
    #[serde(default)]
    pub account_keys: Vec<String>,
}

pub(crate) fn validate(groups: &[AccountEnvironment]) -> Result<(), String> {
    let mut ids = HashSet::new();
    let mut ports = HashSet::new();
    let mut ips = HashSet::new();
    let mut keys = HashSet::new();
    let mut names = HashSet::new();
    for group in groups {
        if group.id.is_empty()
            || !ids.insert(&group.id)
            || group.name.trim().is_empty()
            || !names.insert(group.name.trim())
        {
            return Err("每个环境都需要唯一的名称和标识".into());
        }
        if group.port == 0 || !ports.insert(group.port) {
            return Err("请为每个环境配置不同的本地 HTTP 或混合端口".into());
        }
        if group.exit_ip.is_some_and(|ip| !ips.insert(ip)) {
            return Err("环境出口 IP 重复，请检查 V2Ray 节点路由".into());
        }
        if group
            .account_keys
            .iter()
            .any(|key| key.is_empty() || !keys.insert(key))
        {
            return Err("一个账号只能属于一个环境".into());
        }
    }
    Ok(())
}

impl AppSettings {
    pub(crate) fn environment_for(&self, key: &str) -> Option<&AccountEnvironment> {
        self.account_environments
            .iter()
            .find(|group| group.account_keys.iter().any(|k| k == key))
    }

    pub(crate) fn proxy_port(&self, key: &str) -> Option<u16> {
        self.environment_for(key).map(|group| group.port)
    }
}

pub(crate) fn proxy_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

pub(crate) fn client_builder(port: Option<u16>) -> reqwest::Result<reqwest::ClientBuilder> {
    let builder = reqwest::Client::builder();
    match port {
        Some(port) => Ok(builder
            .no_proxy()
            .proxy(reqwest::Proxy::all(proxy_url(port))?)),
        None => Ok(builder),
    }
}

// Only a user-initiated pin or a switch to an already pinned group contacts ipify.
// No account headers, credentials or identifiers are attached.
pub(crate) async fn check_exit(port: u16) -> Result<IpAddr, String> {
    let client = client_builder(Some(port))
        .map_err(|e| e.to_string())?
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get("https://api.ipify.org")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|_| format!("无法通过本地端口 {port} 检测出口，请检查 V2Ray 节点"))?;
    response
        .text()
        .await
        .map_err(|e| e.to_string())?
        .trim()
        .parse()
        .map_err(|_| "出口检测没有返回有效 IP".to_string())
}

pub(crate) async fn switch_port(
    store: &AccountsStore,
    id: &str,
    launch: bool,
) -> Result<Option<u16>, String> {
    if store.settings.account_environments.is_empty() {
        return Ok(None);
    }
    let account = store
        .accounts
        .iter()
        .find(|a| a.id == id)
        .ok_or("找不到要切换的账号")?;
    let group = store.settings.environment_for(&account.account_key());
    let leaving_group = store.accounts.iter().any(|a| {
        Some(&a.id) == store.settings.active_account_id.as_ref()
            && store.settings.proxy_port(&a.account_key()).is_some()
    });
    if !launch && (group.is_some() || leaving_group) {
        return Err("切换环境需要重启 Codex，请开启切换后启动 Codex".into());
    }
    let Some(group) = group else { return Ok(None) };
    if !cfg!(target_os = "windows") {
        return Err("环境代理启动目前仅支持 Windows 桌面版".into());
    }
    if let Some(expected) = group.exit_ip {
        let actual = check_exit(group.port).await?;
        if actual != expected {
            return Err(format!(
                "{} 出口不匹配，预期 {expected}，实际 {actual}，已取消切换",
                group.name
            ));
        }
    } else {
        tokio::time::timeout(
            Duration::from_secs(2),
            tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, group.port)),
        )
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| {
            format!(
                "{} 的本地代理端口 {} 不可用，已取消切换",
                group.name, group.port
            )
        })?;
    }
    Ok(Some(group.port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    fn group(id: &str, port: u16, keys: &[&str]) -> AccountEnvironment {
        AccountEnvironment {
            id: id.into(),
            name: id.into(),
            port,
            remark: String::new(),
            exit_ip: None,
            account_keys: keys.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[tokio::test]
    async fn switch_uses_the_saved_group_and_requires_a_restart() {
        let mut store: AccountsStore = serde_json::from_value(serde_json::json!({
            "accounts": [
                {"id":"one","label":"one","accountId":"one","authJson":{},"addedAt":1,"updatedAt":1},
                {"id":"other","label":"other","accountId":"other","authJson":{},"addedAt":1,"updatedAt":1}
            ]
        })).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let key = store.accounts[0].account_key();
        store.settings.account_environments = vec![group("A", port, &[&key])];
        let mut store: AccountsStore =
            serde_json::from_slice(&serde_json::to_vec(&store).unwrap()).unwrap();
        assert!(switch_port(&store, "one", false).await.is_err());
        assert_eq!(switch_port(&store, "other", true).await.unwrap(), None);
        #[cfg(target_os = "windows")]
        assert_eq!(switch_port(&store, "one", true).await.unwrap(), Some(port));
        store.settings.active_account_id = Some("one".into());
        assert!(switch_port(&store, "other", false).await.is_err());
        store.delete_account_by_id("one").unwrap();
        assert_eq!(store.settings.proxy_port(&key), None);
    }

    #[test]
    fn rejects_ambiguous_routes_and_reads_old_settings() {
        let old: AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.proxy_port("one"), None);
        let mut groups = vec![
            group("A", 18081, &["one", "two"]),
            group("B", 18082, &["three"]),
        ];
        validate(&groups).unwrap();
        groups[1].port = 18081;
        assert!(validate(&groups).is_err());
        groups[1].port = 18082;
        groups[1].account_keys.push("one".into());
        assert!(validate(&groups).is_err());
        groups[1].account_keys.clear();
        for g in &mut groups {
            g.exit_ip = Some("192.0.2.1".parse().unwrap());
        }
        assert!(validate(&groups).is_err());
    }

    async fn test_proxy(label: &'static str, count: usize) -> u16 {
        let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = server.local_addr().unwrap().port();
        tokio::spawn(async move {
            for _ in 0..count {
                let (mut stream, _) = server.accept().await.unwrap();
                let mut buffer = [0; 1024];
                let n = stream.read(&mut buffer).await.unwrap();
                assert!(buffer[..n].starts_with(b"GET http://example.invalid/"));
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\n{label}"
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        });
        port
    }

    #[tokio::test]
    async fn simultaneous_requests_use_only_the_assigned_listener() {
        let a = test_proxy("A", 2).await;
        let b = test_proxy("B", 1).await;
        let settings = AppSettings {
            account_environments: vec![group("A", a, &["one", "two"]), group("B", b, &["three"])],
            ..Default::default()
        };
        let fetch = |key| {
            let port = settings.proxy_port(key);
            async move {
                client_builder(port)
                    .unwrap()
                    .timeout(Duration::from_secs(3))
                    .build()
                    .unwrap()
                    .get("http://example.invalid/")
                    .send()
                    .await
                    .unwrap()
                    .text()
                    .await
                    .unwrap()
            }
        };
        let results = tokio::join!(fetch("one"), fetch("three"), fetch("two"));
        assert_eq!(results, ("A".into(), "B".into(), "A".into()));
    }

    #[tokio::test]
    async fn offline_listener_never_falls_back_to_direct() {
        let destination = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = proxy.local_addr().unwrap().port();
        drop(proxy);
        let client = client_builder(Some(port))
            .unwrap()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        let url = format!("http://{}/", destination.local_addr().unwrap());
        let failure = client.get(url).send().await.unwrap_err();
        assert!(failure.is_connect() || failure.is_timeout(), "{failure}");
        // A direct fallback would leave a connection queued even if its response timed out.
        assert!(
            tokio::time::timeout(Duration::from_millis(50), destination.accept())
                .await
                .is_err()
        );
    }
}
