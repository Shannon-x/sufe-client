//! Outbound mode: how the kernel decides where traffic goes.
//!
//! * `Rule`   — follow the subscription's routing rules (the default).
//! * `Global` — send everything through the node the user picked.
//! * `Direct` — keep the tunnel up but send everything straight out.
//!
//! The mode is written into the profile at connect time, so it also applies
//! behind the privileged helper/service where the UI is not allowed to
//! mutate `/configs` at runtime.

use serde::{Deserialize, Serialize};
use serde_yaml::{Mapping, Value};

use crate::error::{Result, XboardError};

/// Name of mihomo's built-in catch-all selector used by `mode: global`.
pub const GLOBAL_GROUP: &str = "GLOBAL";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboundMode {
    #[default]
    Rule,
    Global,
    Direct,
}

impl OutboundMode {
    /// The value mihomo expects for its top-level `mode` key.
    pub fn as_str(self) -> &'static str {
        match self {
            OutboundMode::Rule => "rule",
            OutboundMode::Global => "global",
            OutboundMode::Direct => "direct",
        }
    }
}

/// Force the profile's top-level `mode` to the user's choice.
pub fn apply_outbound_mode(yaml: &str, mode: OutboundMode) -> Result<String> {
    let mut doc: Mapping = match serde_yaml::from_str::<Value>(yaml)? {
        Value::Mapping(m) => m,
        Value::Null => Mapping::new(),
        other => {
            return Err(XboardError::Config(format!(
                "expected mihomo YAML root mapping, got {other:?}"
            )));
        }
    };
    doc.insert(
        Value::String("mode".into()),
        Value::String(mode.as_str().into()),
    );
    Ok(serde_yaml::to_string(&Value::Mapping(doc))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode_of(yaml: &str) -> String {
        let doc: Value = serde_yaml::from_str(yaml).unwrap();
        doc.get("mode").and_then(Value::as_str).unwrap().to_string()
    }

    #[test]
    fn overrides_subscription_mode_and_keeps_other_keys() {
        let source = "mode: global\nmixed-port: 7890\nrules: ['MATCH,DIRECT']\n";
        for mode in [
            OutboundMode::Rule,
            OutboundMode::Global,
            OutboundMode::Direct,
        ] {
            let out = apply_outbound_mode(source, mode).unwrap();
            assert_eq!(mode_of(&out), mode.as_str());
            let doc: Value = serde_yaml::from_str(&out).unwrap();
            assert_eq!(doc.get("mixed-port").and_then(Value::as_u64), Some(7890));
            assert!(doc.get("rules").is_some());
        }
    }

    #[test]
    fn adds_mode_when_missing_and_rejects_non_mapping_roots() {
        assert_eq!(
            mode_of(&apply_outbound_mode("mixed-port: 1\n", OutboundMode::Direct).unwrap()),
            "direct"
        );
        assert_eq!(
            mode_of(&apply_outbound_mode("", OutboundMode::Rule).unwrap()),
            "rule"
        );
        assert!(apply_outbound_mode("- a\n- b\n", OutboundMode::Rule).is_err());
    }

    #[test]
    fn serializes_as_snake_case_for_the_ui() {
        assert_eq!(
            serde_json::to_string(&OutboundMode::Global).unwrap(),
            "\"global\""
        );
        assert_eq!(
            serde_json::from_str::<OutboundMode>("\"direct\"").unwrap(),
            OutboundMode::Direct
        );
        assert_eq!(OutboundMode::default(), OutboundMode::Rule);
    }
}
