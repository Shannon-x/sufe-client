//! Measure real proxy latency with a short-lived, controller-only mihomo.
//! Subscription credentials go through stdin and never appear in arguments.
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    process::Stdio,
    time::Duration,
};

use futures::{stream, StreamExt};
use serde_yaml::{Mapping, Value};
use tokio::{io::AsyncWriteExt, process::Command};

use super::{KernelConfig, KernelDriver, MihomoDriver};
use crate::{
    profile::privileged::{sanitize_proxy, MAX_CONFIG_BYTES},
    Result, XboardError,
};

pub const MAX_PROBE_NODES: usize = 64;
pub const DELAY_URL: &str = "https://www.gstatic.com/generate_204";

fn config(
    body: &[u8],
    names: &[String],
    address: &str,
    secret: &str,
) -> Result<(String, Vec<String>)> {
    if body.len() > MAX_CONFIG_BYTES || names.is_empty() || names.len() > MAX_PROBE_NODES {
        return Err(XboardError::Config("Invalid latency test batch".into()));
    }
    let doc: Value = serde_yaml::from_slice(body)?;
    let nodes = doc
        .get("proxies")
        .and_then(Value::as_sequence)
        .ok_or_else(|| XboardError::Config("Missing inline subscription nodes".into()))?;
    let by_name: HashMap<_, _> = nodes
        .iter()
        .filter_map(|p| Some((p.get("name")?.as_str()?, p)))
        .collect();
    // A malformed or unsupported member must not invalidate the other tests.
    // Include each requested node only when its dialer chain is complete.
    let mut included = HashMap::new();
    let mut supported = Vec::new();
    for name in names {
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut current = name.as_str();
        let valid = loop {
            if included.contains_key(current) {
                break true;
            }
            if !seen.insert(current) {
                break false;
            }
            let Some(raw) = by_name.get(current) else {
                break false;
            };
            let Ok(node) = sanitize_proxy(raw) else {
                break false;
            };
            chain.push((current, node));
            match raw.get("dialer-proxy").and_then(Value::as_str) {
                Some(next) if !next.is_empty() && next != "DIRECT" => current = next,
                _ => break true,
            }
        };
        if valid {
            included.extend(chain);
            supported.push(name.clone());
        }
    }
    let proxies = included.into_values().collect();
    let mut config = Mapping::new();
    config.insert("proxies".into(), Value::Sequence(proxies));
    config.insert("external-controller".into(), address.into());
    config.insert("secret".into(), secret.into());
    config.insert("log-level".into(), "silent".into());
    config.insert("allow-lan".into(), false.into());
    config.insert("rules".into(), Value::Sequence(vec!["MATCH,DIRECT".into()]));
    Ok((serde_yaml::to_string(&config)?, supported))
}

pub async fn probe_subscription(
    binary: &Path,
    body: &[u8],
    names: &[String],
) -> Result<HashMap<String, Option<u32>>> {
    probe(binary, body, names, DELAY_URL).await
}

async fn probe(
    binary: &Path,
    body: &[u8],
    names: &[String],
    target: &str,
) -> Result<HashMap<String, Option<u32>>> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let address = listener.local_addr()?.to_string();
    let secret = uuid::Uuid::new_v4().simple().to_string();
    let (yaml, available) = config(body, names, &address, &secret)?;
    let mut results: HashMap<_, _> = names.iter().map(|n| (n.clone(), None)).collect();
    if available.is_empty() {
        return Ok(results);
    }
    let home = tempfile::tempdir()?;
    let mut command = Command::new(binary);
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("CLASH_")
        {
            command.env_remove(key);
        }
    }
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    drop(listener);
    let mut child = command
        .arg("-d")
        .arg(home.path())
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(yaml.as_bytes())
        .await?;
    let driver = MihomoDriver::new();
    let cfg = KernelConfig::Mihomo {
        controller_addr: address,
        controller_secret: secret,
    };
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if child.try_wait()?.is_some() {
            return Err(XboardError::Kernel(
                "Latency probe could not load the selected nodes".into(),
            ));
        }
        if (driver.is_running().await || driver.start(&cfg).await.is_ok())
            && driver.proxies().await.is_ok_and(|groups| {
                // /version can respond before mihomo publishes the profile.
                groups
                    .iter()
                    .any(|g| g.name == "GLOBAL" && g.all.contains(&available[0]))
            })
        {
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            return Err(XboardError::KernelStartTimeout);
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }

    let samples = stream::iter(available)
        .map(|name| {
            let driver = &driver;
            async move {
                let delay = driver
                    .latency_test(&name, target, 5_000)
                    .await
                    .ok()
                    .filter(|delay| *delay != u32::MAX);
                (name, delay)
            }
        })
        .buffer_unordered(5);
    results.extend(samples.collect::<Vec<_>>().await);
    driver.stop().await?;
    child.kill().await?;
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostic_config_omits_listeners_rules_and_unselected_credentials() {
        let yaml = br#"tun: { enable: true }
mixed-port: 7890
allow-lan: true
listeners: [{port: 8888}]
rules: ['MATCH,REJECT']
proxies:
  - {name: test, type: socks5, server: example.org, port: 443, dialer-proxy: upstream}
  - {name: upstream, type: http, server: example.com, port: 80}
  - {name: unrelated, type: http, server: example.com, port: 81}
  - {name: unsupported, type: made-up, server: example.org, port: 9}
  - {name: cycle, type: socks5, server: example.org, port: 9, dialer-proxy: cycle}
"#;
        let (text, matched) = config(
            yaml,
            &[
                "test".into(),
                "removed".into(),
                "unsupported".into(),
                "cycle".into(),
            ],
            "127.0.0.1:2222",
            "secret",
        )
        .unwrap();
        assert_eq!(matched, ["test"]);
        let doc: Value = serde_yaml::from_str(&text).unwrap();
        assert_eq!(doc["proxies"].as_sequence().unwrap().len(), 2);
        assert_eq!(doc["allow-lan"].as_bool(), Some(false));
        for key in ["tun", "mixed-port", "listeners"] {
            assert!(doc.get(key).is_none());
        }
        assert!(!text.contains("unrelated"));
    }

    // Run against the exact bundled sidecar, with a local HTTP proxy fixture.
    #[tokio::test]
    #[ignore = "requires SUFE_TEST_MIHOMO pointing to the bundled binary"]
    async fn real_kernel_probes_without_a_tunnel() {
        use tokio::io::{AsyncBufReadExt, BufReader};
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = BufReader::new(socket);
            let mut line = String::new();
            for request in 0..2 {
                line.clear();
                socket.read_line(&mut line).await.unwrap();
                let connect = line.starts_with("CONNECT ");
                if request == 0 {
                    assert!(line.contains("probe.test"));
                }
                loop {
                    line.clear();
                    if socket.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                if connect {
                    socket
                        .get_mut()
                        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                        .await
                        .unwrap();
                } else {
                    // The real controller treats a delay rounded to 0 ms as a failure.
                    tokio::time::sleep(Duration::from_millis(15)).await;
                    socket
                        .get_mut()
                        .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                        .await
                        .unwrap();
                    return;
                }
            }
        });
        let subscription =
            format!("proxies: [{{name: local, type: http, server: 127.0.0.1, port: {port}}}]");
        let path = std::env::var_os("SUFE_TEST_MIHOMO").expect("SUFE_TEST_MIHOMO");
        let result = probe(
            Path::new(&path),
            subscription.as_bytes(),
            &["local".into()],
            "http://probe.test/",
        )
        .await
        .unwrap();
        assert!(result["local"].is_some_and(|delay| delay >= 10));
        server.await.unwrap();
    }
}
