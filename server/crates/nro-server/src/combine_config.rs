// The inventory can still store legacy 9–10 star equipment. Only upgrades stop at 8.
pub const MAX_UPGRADE_STARS: i32 = 8;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, PartialEq)]
pub struct CombineConfig {
    pub max_stars: i32,
    pub require_option_228_for_high_star_upgrade: bool,
    pub pha_le_hoa_ratios: [f32; 8],
    pub pha_le_hoa_golds: [i64; 8],
    pub pha_le_hoa_gems: [i64; 8],
    pub ep_sao_gem_costs: [i64; 8],
}

impl Default for CombineConfig {
    fn default() -> Self {
        Self {
            max_stars: MAX_UPGRADE_STARS,
            require_option_228_for_high_star_upgrade: false, // Default false to match AWN
            pha_le_hoa_ratios: [70.0, 50.0, 30.0, 20.0, 10.0, 5.0, 0.5, 0.25],
            pha_le_hoa_golds: [
                5_000_000,
                10_000_000,
                20_000_000,
                40_000_000,
                60_000_000,
                90_000_000,
                130_000_000,
                160_000_000,
            ],
            pha_le_hoa_gems: [1, 2, 3, 4, 5, 6, 7, 20],
            ep_sao_gem_costs: [10, 10, 10, 10, 10, 10, 10, 200],
        }
    }
}

impl CombineConfig {
    pub fn star_limit(&self) -> i32 {
        self.max_stars.clamp(1, MAX_UPGRADE_STARS)
    }

    #[must_use]
    pub fn pha_le_hoa_cost(&self, star: i32) -> (f32, i64, i64) {
        let index = (star.max(0) as usize).min(7);
        let ratio = self.pha_le_hoa_ratios[index];
        let gold = self.pha_le_hoa_golds[index];
        let gem = self.pha_le_hoa_gems[index].max(0);
        (ratio, gold, gem)
    }

    #[must_use]
    pub fn ep_sao_gem_cost(&self, star: i32) -> i64 {
        let index = (star.max(0) as usize).min(7);
        self.ep_sao_gem_costs[index]
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.max_stars < 1 || self.max_stars > MAX_UPGRADE_STARS {
            return Err(format!(
                "Giới hạn sao không hợp lệ, phải từ 1 đến {MAX_UPGRADE_STARS}"
            ));
        }
        for (i, &ratio) in self.pha_le_hoa_ratios.iter().enumerate() {
            if ratio <= 0.0 || ratio > 100.0 {
                return Err(format!("Tỉ lệ pha lê hóa mốc {i} không hợp lệ ({ratio}%)"));
            }
        }
        for (i, &gold) in self.pha_le_hoa_golds.iter().enumerate() {
            if gold < 0 {
                return Err(format!("Chi phí vàng mốc {i} không được âm ({gold})"));
            }
        }
        for (i, &gem) in self.pha_le_hoa_gems.iter().enumerate() {
            if gem < 0 {
                return Err(format!("Chi phí ngọc mốc {i} không được âm ({gem})"));
            }
        }
        for (i, &cost) in self.ep_sao_gem_costs.iter().enumerate() {
            if cost < 0 {
                return Err(format!("Chi phí ép sao mốc {i} không được âm ({cost})"));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn to_json(&self) -> String {
        let ratios = self
            .pha_le_hoa_ratios
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let golds = self
            .pha_le_hoa_golds
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let gems = self
            .pha_le_hoa_gems
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let costs = self
            .ep_sao_gem_costs
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        format!(
            r#"{{"max_stars":{},"require_option_228_for_high_star_upgrade":{},"pha_le_hoa_ratios":[{}],"pha_le_hoa_golds":[{}],"pha_le_hoa_gems":[{}],"ep_sao_gem_costs":[{}]}}"#,
            self.max_stars,
            self.require_option_228_for_high_star_upgrade,
            ratios,
            golds,
            gems,
            costs
        )
    }

    #[must_use]
    pub fn from_json(json: &str) -> Option<Self> {
        let mut cfg = Self::default();
        if let Some(start) = json.find(r#""max_stars":"#) {
            let rest = &json[start + 12..];
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            if let Ok(ms) = rest[..end].parse::<i32>() {
                cfg.max_stars = ms.min(MAX_UPGRADE_STARS);
            }
        }
        if let Some(start) = json.find(r#""require_option_228_for_high_star_upgrade":"#) {
            let rest = &json[start + 43..];
            if rest.starts_with("true") {
                cfg.require_option_228_for_high_star_upgrade = true;
            } else if rest.starts_with("false") {
                cfg.require_option_228_for_high_star_upgrade = false;
            }
        }
        let extract_f32_array = |key: &str, target: &mut [f32; 8]| {
            if let Some(start) = json.find(key) {
                let rest = &json[start + key.len()..];
                if let Some(bracket_start) = rest.find('[') {
                    let after_bracket = &rest[bracket_start + 1..];
                    if let Some(bracket_end) = after_bracket.find(']') {
                        let content = &after_bracket[..bracket_end];
                        let nums: Vec<f32> = content
                            .split(',')
                            .filter_map(|s| s.trim().parse::<f32>().ok())
                            .collect();
                        if nums.len() == 8 {
                            target.copy_from_slice(&nums);
                        }
                    }
                }
            }
        };
        let extract_i64_array = |key: &str, target: &mut [i64; 8]| {
            if let Some(start) = json.find(key) {
                let rest = &json[start + key.len()..];
                if let Some(bracket_start) = rest.find('[') {
                    let after_bracket = &rest[bracket_start + 1..];
                    if let Some(bracket_end) = after_bracket.find(']') {
                        let content = &after_bracket[..bracket_end];
                        let nums: Vec<i64> = content
                            .split(',')
                            .filter_map(|s| s.trim().parse::<i64>().ok())
                            .collect();
                        if nums.len() == 8 {
                            target.copy_from_slice(&nums);
                        }
                    }
                }
            }
        };
        extract_f32_array(r#""pha_le_hoa_ratios""#, &mut cfg.pha_le_hoa_ratios);
        extract_i64_array(r#""pha_le_hoa_golds""#, &mut cfg.pha_le_hoa_golds);
        extract_i64_array(r#""pha_le_hoa_gems""#, &mut cfg.pha_le_hoa_gems);
        extract_i64_array(r#""ep_sao_gem_costs""#, &mut cfg.ep_sao_gem_costs);

        if cfg.validate().is_ok() {
            Some(cfg)
        } else {
            None
        }
    }

    pub fn save_to_dir(&self, runtime_dir: &Path) -> Result<(), io::Error> {
        if nro_database::storage::enabled() {
            return nro_database::storage::write(
                &runtime_dir.join("combine_config.json"),
                &self.to_json(),
            );
        }
        fs::create_dir_all(runtime_dir)?;
        let target = runtime_dir.join("combine_config.json");
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = runtime_dir.join(format!(
            "combine_config.json.tmp.{}.{}",
            std::process::id(),
            nonce
        ));
        fs::write(&tmp, self.to_json())?;
        if let Err(error) = fs::rename(&tmp, &target) {
            if target.is_file() {
                let _ = fs::remove_file(&target);
                fs::rename(&tmp, &target).inspect_err(|_| {
                    let _ = fs::remove_file(&tmp);
                })?;
            } else {
                let _ = fs::remove_file(&tmp);
                return Err(error);
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn load_from_dir(runtime_dir: &Path) -> Self {
        let path = runtime_dir.join("combine_config.json");
        if nro_database::storage::enabled() {
            return match nro_database::storage::read(&path) {
                Ok(body) => Self::from_json(&body).expect("Invalid MongoDB combine configuration"),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
                Err(error) => panic!("Cannot load MongoDB combine configuration: {error}"),
            };
        }
        fs::read_to_string(&path)
            .ok()
            .and_then(|content| Self::from_json(&content))
            .unwrap_or_default()
    }
}
