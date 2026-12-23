use crate::{AdvertisedAddress, ConfigError};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs, io,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SystemConfig {
    pub ip: Option<String>,
    pub bind_ip: Option<Ipv4Addr>,
    pub game_port: Option<u16>,
    pub account_web_bind: Option<SocketAddr>,
    pub rates: Option<RateConfig>,
    pub event: EventConfig,
    pub clan: crate::clan_progression::ClanConfig,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RateConfig {
    pub tnsm: u16,
    pub disciple_tnsm: u16,
    pub gold: u16,
    pub item_drop: u16,
}

impl Default for RateConfig {
    fn default() -> Self {
        Self {
            tnsm: 5,
            disciple_tnsm: 5,
            gold: 1,
            item_drop: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EventConfig {
    pub enabled: bool,
    pub tnsm: u16,
    pub gold: u16,
    pub item_drop: u16,
}

impl Default for EventConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            tnsm: 1,
            gold: 1,
            item_drop: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuntimeRates {
    pub tnsm: u16,
    pub disciple_tnsm: u16,
    pub gold_percent: u16,
    pub item_drop_percent: u16,
}

impl SystemConfig {
    pub fn load() -> Result<Self, ConfigError> {
        if let Some(path) = std::env::var_os("NRO_CONFIG_PATH").filter(|path| !path.is_empty()) {
            return Self::read(Path::new(&path));
        }
        let mut candidates = vec![
            PathBuf::from("config.json"),
            PathBuf::from("../config.json"),
        ];
        if let Ok(executable) = std::env::current_exe()
            && let Some(directory) = executable.parent()
        {
            candidates.extend(
                directory
                    .ancestors()
                    .take(4)
                    .map(|path| path.join("config.json")),
            );
        }
        for path in candidates {
            match fs::read_to_string(&path) {
                Ok(body) => return Self::parse(&body).map_err(|error| file_error(&path, error)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(file_error(&path, error)),
            }
        }
        Ok(Self::default())
    }

    fn read(path: &Path) -> Result<Self, ConfigError> {
        let body = fs::read_to_string(path).map_err(|error| file_error(path, error))?;
        Self::parse(&body).map_err(|error| file_error(path, error))
    }

    pub fn parse(body: &str) -> Result<Self, ConfigError> {
        let config: Self = serde_json::from_str(body.trim_start_matches('\u{feff}'))
            .map_err(|error| file_error(Path::new("config.json"), error))?;
        if let Some(host) = &config.ip {
            format!("{host}:{}", config.game_port.unwrap_or(14_445))
                .parse::<AdvertisedAddress>()
                .map_err(|error| file_error(Path::new("config.json"), error))?;
            if host
                .parse::<Ipv4Addr>()
                .is_ok_and(|ip| ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast())
            {
                return Err(invalid(
                    "ip must be a reachable IPv4 address or DNS hostname",
                ));
            }
        }
        if config.game_port == Some(0)
            || config
                .account_web_bind
                .is_some_and(|address| address.port() == 0)
        {
            return Err(invalid("ports must be between 1 and 65535"));
        }
        config.effective_rates()?;
        config.clan.validate().map_err(|error| invalid(&error))?;
        Ok(config)
    }

    pub fn apply_properties(
        &self,
        properties: &mut HashMap<String, String>,
    ) -> Result<(), ConfigError> {
        for (key, value) in [
            ("server.advertised_host", self.ip.clone()),
            ("server.ip", self.bind_ip.map(|ip| ip.to_string())),
            ("server.port", self.game_port.map(|port| port.to_string())),
            (
                "server.account_web_bind",
                self.account_web_bind.map(|address| address.to_string()),
            ),
            (
                "server.exp_rate",
                self.effective_rates()?.map(|rates| rates.tnsm.to_string()),
            ),
        ] {
            if let Some(value) = value {
                properties.insert(key.to_owned(), value);
            }
        }
        Ok(())
    }

    pub fn effective_rates(&self) -> Result<Option<RuntimeRates>, ConfigError> {
        if self.event.enabled && self.rates.is_none() {
            return Err(invalid("event.enabled requires a rates section"));
        }
        for (name, multiplier) in [
            ("event.tnsm", self.event.tnsm),
            ("event.gold", self.event.gold),
            ("event.item_drop", self.event.item_drop),
        ] {
            checked_multiplier(name, multiplier, 1, 100)?;
        }
        let Some(rates) = self.rates else {
            return Ok(None);
        };
        let event = if self.event.enabled {
            self.event
        } else {
            EventConfig::default()
        };
        Ok(Some(RuntimeRates {
            tnsm: checked_multiplier("rates.tnsm", rates.tnsm, event.tnsm, u16::MAX)?,
            disciple_tnsm: checked_multiplier(
                "rates.disciple_tnsm",
                rates.disciple_tnsm,
                event.tnsm,
                u16::MAX,
            )?,
            gold_percent: checked_multiplier("rates.gold", rates.gold, event.gold, 100)? * 100,
            item_drop_percent: checked_multiplier(
                "rates.item_drop",
                rates.item_drop,
                event.item_drop,
                100,
            )? * 100,
        }))
    }
}

fn checked_multiplier(
    name: &'static str,
    base: u16,
    event: u16,
    maximum: u16,
) -> Result<u16, ConfigError> {
    base.checked_mul(event)
        .filter(|value| *value > 0 && *value <= maximum)
        .ok_or_else(|| ConfigError::InvalidValue {
            name,
            value: format!("{base} x {event}; expected 1..={maximum}"),
        })
}

fn file_error(path: &Path, error: impl std::fmt::Display) -> ConfigError {
    ConfigError::InvalidValue {
        name: "config.json",
        value: format!("{}: {error}", path.display()),
    }
}

fn invalid(message: &str) -> ConfigError {
    ConfigError::InvalidValue {
        name: "config.json",
        value: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_overrides_legacy_network_properties() {
        let config = SystemConfig::parse(r#"{"ip":"10.138.3.203","bind_ip":"0.0.0.0","game_port":15555,"account_web_bind":"0.0.0.0:8081"}"#).unwrap();
        let mut properties = HashMap::from([(
            "server.advertised_host".to_owned(),
            "192.168.1.128".to_owned(),
        )]);
        config.apply_properties(&mut properties).unwrap();
        assert_eq!(properties["server.advertised_host"], "10.138.3.203");
        assert_eq!(properties["server.ip"], "0.0.0.0");
        assert_eq!(properties["server.port"], "15555");
        assert_eq!(properties["server.account_web_bind"], "0.0.0.0:8081");
        assert_eq!(config.effective_rates().unwrap(), None);
    }

    #[test]
    fn event_multiplies_base_rates_for_players_and_disciples() {
        let config = SystemConfig::parse(r#"{"rates":{"tnsm":5,"disciple_tnsm":3,"gold":2,"item_drop":2},"event":{"enabled":true,"tnsm":3,"gold":2,"item_drop":3}}"#).unwrap();
        assert_eq!(
            config.effective_rates().unwrap(),
            Some(RuntimeRates {
                tnsm: 15,
                disciple_tnsm: 9,
                gold_percent: 400,
                item_drop_percent: 600,
            })
        );
    }

    #[test]
    fn disabled_event_preserves_base_rates() {
        let config = SystemConfig::parse(
            r#"{"rates":{},"event":{"enabled":false,"tnsm":3,"gold":3,"item_drop":3}}"#,
        )
        .unwrap();
        assert_eq!(
            config.effective_rates().unwrap(),
            Some(RuntimeRates {
                tnsm: 5,
                disciple_tnsm: 5,
                gold_percent: 100,
                item_drop_percent: 100,
            })
        );
    }

    #[test]
    fn rejects_typos_invalid_addresses_and_overflow_instead_of_silent_fallback() {
        for body in [
            "{",
            r#"{"unknown":1}"#,
            r#"{"rates":{"tnms":2}}"#,
            r#"{"ip":"http://10.0.0.1:14445"}"#,
            r#"{"ip":"0.0.0.0"}"#,
            r#"{"game_port":0}"#,
            r#"{"game_port":65536}"#,
            r#"{"account_web_bind":"0.0.0.0:0"}"#,
            r#"{"rates":{"tnsm":0}}"#,
            r#"{"rates":{"gold":101}}"#,
            r#"{"rates":{"item_drop":-1}}"#,
            r#"{"rates":{"gold":1.5}}"#,
            r#"{"rates":{"tnsm":65535},"event":{"enabled":true,"tnsm":2}}"#,
            r#"{"rates":{"item_drop":100},"event":{"enabled":true,"item_drop":2}}"#,
            r#"{"event":{"enabled":true}}"#,
        ] {
            assert!(SystemConfig::parse(body).is_err(), "accepted {body}");
        }
        assert!(SystemConfig::parse("\u{feff}{}").is_ok());
    }

    #[test]
    fn checked_in_configuration_is_valid() {
        SystemConfig::parse(include_str!("../../../config.json")).unwrap();
    }
}
