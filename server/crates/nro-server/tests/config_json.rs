use nro_server::AppConfig;
use serde_json::{Value, json};
use std::{
    env, fs,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

struct ConfigFixture(PathBuf);

impl Drop for ConfigFixture {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("config.json"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn configuration_probe() {
    let Ok(expected) = env::var("NRO_CONFIG_PROBE_EXPECT") else {
        return;
    };
    let expected: Value = serde_json::from_str(&expected).unwrap();
    let result = AppConfig::from_env();
    if expected.get("error") == Some(&Value::Bool(true)) {
        assert!(result.is_err(), "unexpected config: {result:?}");
        return;
    }
    let config = result.unwrap();
    let actual = json!({
        "ip": config.advertised_addr.host(),
        "port": config.advertised_addr.port(),
        "exp_rate": config.exp_rate,
        "rates": config.runtime_rates.map(|rates| json!({
            "tnsm": rates.tnsm, "disciple_tnsm": rates.disciple_tnsm,
            "gold_percent": rates.gold_percent, "item_drop_percent": rates.item_drop_percent,
        })),
    });
    assert_eq!(actual, expected);
}

fn probe(body: Option<&str>, expected: Value, overrides: &[(&str, &str)]) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let fixture =
        ConfigFixture(env::temp_dir().join(format!("nro-config-{}-{stamp}", std::process::id())));
    fs::create_dir(&fixture.0).unwrap();
    let path = fixture.0.join("config.json");
    if let Some(body) = body {
        fs::write(&path, body).unwrap();
    }
    let mut command = Command::new(env::current_exe().unwrap());
    for (name, _) in env::vars_os() {
        if name.to_string_lossy().starts_with("NRO_") {
            command.env_remove(name);
        }
    }
    let output = command
        .args(["--exact", "configuration_probe", "--nocapture"])
        .env("NRO_CONFIG_PATH", path)
        .env("NRO_CONFIG_PROBE_EXPECT", expected.to_string())
        .envs(overrides.iter().copied())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "probe failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn json_applies_network_and_event_rates_to_app_config() {
    probe(
        Some(
            r#"{"ip":"10.4.5.6","game_port":15555,"rates":{"tnsm":5,"disciple_tnsm":2,"gold":2},"event":{"enabled":true,"tnsm":3,"gold":2,"item_drop":3}}"#,
        ),
        json!({
            "ip":"10.4.5.6", "port":15555, "exp_rate":15,
            "rates":{"tnsm":15,"disciple_tnsm":6,"gold_percent":400,"item_drop_percent":300},
        }),
        &[],
    );
}

#[test]
fn explicit_environment_overrides_still_take_priority() {
    probe(
        Some(r#"{"ip":"10.4.5.6","game_port":15555,"rates":{},"event":{"enabled":true,"tnsm":3}}"#),
        json!({
            "ip":"game.example.com", "port":16666, "exp_rate":2,
            "rates":{"tnsm":2,"disciple_tnsm":15,"gold_percent":100,"item_drop_percent":100},
        }),
        &[
            ("NRO_ADVERTISED_HOST", "game.example.com"),
            ("NRO_BIND_PORT", "16666"),
            ("NRO_EXP_RATE", "2"),
        ],
    );
}

#[test]
fn missing_or_invalid_explicit_json_never_silently_uses_old_settings() {
    probe(None, json!({"error":true}), &[]);
    probe(Some("{"), json!({"error":true}), &[]);
    probe(Some(r#"{"rates":{"gold":0}}"#), json!({"error":true}), &[]);
}
