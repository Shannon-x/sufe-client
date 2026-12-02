//! Desktop network preferences. Unset ports are allocated by the OS at connect.
use crate::error::{Result, XboardError};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Silent,
    Error,
    Warning,
    #[default]
    Info,
    Debug,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default)]
pub struct NetworkSettings {
    pub mixed_port: Option<u16>,
    pub allow_lan: bool,
    pub ipv6: bool,
    pub log_level: LogLevel,
    pub bypass_domains: Vec<String>,
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            mixed_port: None,
            allow_lan: false,
            ipv6: true,
            log_level: LogLevel::Info,
            bypass_domains: Vec::new(),
        }
    }
}

impl NetworkSettings {
    pub fn validate(&self) -> Result<()> {
        if self.mixed_port.is_some_and(|port| port < 1024) {
            return Err(XboardError::Config("代理端口必须在 1024–65535 之间".into()));
        }
        if self.bypass_domains.len() > 64
            || !self.bypass_domains.iter().all(|domain| {
                let host = domain.strip_prefix("*.").unwrap_or(domain);
                host.len() <= 253
                    && host.split('.').all(|label| {
                        !label.is_empty()
                            && label.len() <= 63
                            && !label.starts_with('-')
                            && !label.ends_with('-')
                            && label
                                .bytes()
                                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                    })
            })
        {
            return Err(XboardError::Config(
                "最多支持 64 个域名，可使用 *.example.com 这样的通配符".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_port_and_domain_overrides() {
        let mut settings = NetworkSettings {
            mixed_port: Some(8888),
            bypass_domains: vec!["*.example.com".into(), "localhost".into()],
            ..Default::default()
        };
        assert!(settings.validate().is_ok());
        settings.mixed_port = Some(80);
        assert!(settings.validate().is_err());
        settings.mixed_port = None;
        for invalid in ["-option", "example..com", "foo/24", "foo,bar", "*"] {
            settings.bypass_domains = vec![invalid.into()];
            assert!(settings.validate().is_err());
        }
    }
}
