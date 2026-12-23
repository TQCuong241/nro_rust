use super::{
    BA_HAT_MIT_NPC_ID, BaHatMitMenu, CombineOperation, OpenNpcMenu, OpenNpcMenuContext,
    RuntimeHandler, SessionState, encode_currency, encode_item_bag_update, encode_npc_menu,
    encode_player_hp, encode_player_mp, encode_player_stats,
};
use crate::combine_config::CombineConfig;
use nro_domain::{
    EQUIPMENT_STAR_COUNT_OPTION_ID, ItemOption, ItemStack, MapId,
    NpcTemplateId, PlayerSnapshot, cap_equipment_star_options,
};
use nro_network::SessionContext;
use nro_protocol::{Message, MessageWriter};

const KAME: MapId = MapId(5);

impl RuntimeHandler {
    pub(super) fn supports_auto_crystal_menu(&self, session_id: u64) -> bool {
        self.client_profiles
            .lock()
            .expect("client profile registry poisoned")
            .get(&session_id)
            .is_some_and(nro_services::ClientProfile::supports_auto_crystal_menu)
    }

    pub(super) fn open_auto_crystal_target_menu(
        &self,
        session: SessionContext,
        player: &PlayerSnapshot,
        equipment_slot: usize,
        material_slot: Option<usize>,
    ) -> Vec<Message> {
        if player.map_id != KAME {
            return Self::notice("Hãy gặp Bà Hạt Mít ở Đảo Kamê");
        }
        let item_at = |slot| {
            player
                .inventory
                .iter()
                .find(|item| usize::from(item.slot) == slot)
        };
        let pick_item = |item: &ItemStack| {
            i8::try_from(item.slot)
                .ok()
                .map(|slot| (slot, item.template_id.0))
        };
        let Some(item) =
            item_at(equipment_slot).filter(|item| self.is_crystalizable_equipment(item))
        else {
            return Self::notice("Trang bị không còn trong hành trang hoặc không thể pha lê hóa");
        };
        let Some(equipment) = pick_item(item) else {
            return Self::notice("Ô trang bị không hợp lệ");
        };
        let (inserted, holes) = Self::crystal_star_state(item);
        let max_stars = self
            .combine_config
            .read()
            .expect("combine config poisoned")
            .star_limit();
        let (material, first_star, last_star, text) = if let Some(slot) = material_slot {
            let Some(crystal) = item_at(slot)
                .filter(|item| item.quantity > 0 && self.is_crystal_item(item))
                .and_then(pick_item)
            else {
                return Self::notice("Sao Pha Lê không còn trong ô đã chọn");
            };
            (
                Some(crystal),
                inserted + 1,
                holes.min(max_stars),
                "Chọn số sao muốn ép\nAuto dùng nguyên liệu ở ô đã chọn và dừng khi đủ sao hoặc thiếu ngọc/nguyên liệu.",
            )
        } else {
            (
                None,
                holes + 1,
                max_stars,
                "Chọn số lỗ sao muốn đập\nAuto dừng khi đạt mốc hoặc thiếu vàng/ngọc.",
            )
        };
        if first_star > last_star {
            return Self::notice("Trang bị đã đầy sao ở chế độ này");
        }
        let labels: Vec<_> = (first_star..=last_star)
            .map(|star| format!("{star} sao"))
            .collect();
        let npc = NpcTemplateId(BA_HAT_MIT_NPC_ID);
        let menu = match encode_npc_menu(
            npc,
            text,
            labels.iter().map(String::as_str).chain(["Từ chối"]),
        ) {
            Ok(menu) => menu,
            Err(error) => {
                return Self::protocol_failure(session, "auto_crystal_target_menu", &error);
            }
        };
        self.open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .insert(
                session.id,
                OpenNpcMenu {
                    map: player.map_id,
                    npc,
                    context: OpenNpcMenuContext::BaHatMit(BaHatMitMenu::AutoCrystalTarget {
                        equipment,
                        material,
                        first_star: first_star as u8,
                        last_star: last_star as u8,
                    }),
                },
            );
        vec![menu]
    }

    pub(super) fn auto_crystal_options(&self, pending: OpenNpcMenu) -> Option<Message> {
        let mode = match pending.context {
            OpenNpcMenuContext::Combine(CombineOperation::Crystalize) => 1,
            OpenNpcMenuContext::Combine(CombineOperation::CrystalInsert) => 2,
            _ => return None,
        };
        if pending.map != KAME || pending.npc.0 != BA_HAT_MIT_NPC_ID {
            return None;
        }
        let config = self.combine_config.read().expect("combine config poisoned");
        Some(Message::new(
            -81,
            vec![
                10,
                mode,
                config.star_limit() as u8,
            ],
        ))
    }

    pub(super) fn auto_crystal_result(summary: &str, detail: &str) -> Vec<Message> {
        let mut writer = MessageWriter::new();
        writer.write_u8(11);
        if writer.write_utf(summary).is_err() || writer.write_utf(detail).is_err() {
            return Self::notice("Không thể hiển thị kết quả ép sao");
        }
        vec![writer.into_message(-81)]
    }

    pub(super) fn handle_auto_crystal_combine(
        &self,
        session: SessionContext,
        target: u8,
        selection: &[(i8, i16)],
    ) -> Vec<Message> {
        let pending = self
            .open_npc_menus
            .lock()
            .expect("NPC menu registry poisoned")
            .get(&session.id)
            .copied();
        let mode = match pending {
            Some(OpenNpcMenu {
                map: KAME,
                npc: NpcTemplateId(BA_HAT_MIT_NPC_ID),
                context: OpenNpcMenuContext::Combine(mode),
            }) => mode,
            _ => return Self::auto_crystal_result("Hãy mở lại tab của Bà Hạt Mít", ""),
        };
        self.run_auto_crystal_combine(session, mode, target, selection)
    }

    pub(super) fn run_auto_crystal_combine(
        &self,
        session: SessionContext,
        mode: CombineOperation,
        target: u8,
        selection: &[(i8, i16)],
    ) -> Vec<Message> {
        let config = self
            .combine_config
            .read()
            .expect("combine config poisoned")
            .clone();
        let target = i32::from(target);
        if !(1..=config.star_limit()).contains(&target) {
            return Self::auto_crystal_result(
                "Mốc sao không hợp lệ",
                "Hãy mở lại tab để cập nhật số sao tối đa.",
            );
        }
        let catalog = self.catalog();
        let result = (|| {
            let mut sessions = self.sessions.lock().expect("session state poisoned");
            let Some(SessionState::Active(active)) = sessions.get_mut(&session.id) else {
                return Err("Phiên đăng nhập đã hết hiệu lực".to_owned());
            };
            if active.map_id != KAME {
                return Err("Hãy gặp Bà Hạt Mít ở Đảo Kamê".to_owned());
            }
            for &(slot, template_id) in selection {
                if !active.inventory.iter().any(|item| {
                    i8::try_from(item.slot) == Ok(slot)
                        && item.template_id.0 == template_id
                        && item.quantity > 0
                }) {
                    return Err("Vật phẩm đã thay đổi. Hãy chọn lại".to_owned());
                }
            }
            let mut candidate = active.as_ref().clone();
            let (summary, detail, inserted) = match (mode, selection) {
                (CombineOperation::Crystalize, [(slot, _)]) => {
                    let slot =
                        usize::try_from(*slot).map_err(|_| "Ô trang bị không hợp lệ".to_owned())?;
                    let (summary, detail) =
                        self.crystalize_to_target(&mut candidate, slot, target, &config)?;
                    (summary, detail, false)
                }
                (CombineOperation::CrystalInsert, [(first, _), (second, _)]) => {
                    let (equipment_slot, crystal_slot) = self
                        .crystal_insert_slots(&candidate, &[*first, *second])
                        .ok_or_else(|| "Hãy chọn một trang bị và một ô Sao Pha Lê".to_owned())?;
                    let (summary, detail) = self.insert_to_target(
                        &mut candidate,
                        equipment_slot,
                        crystal_slot,
                        target,
                        &config,
                    )?;
                    candidate.refresh_derived_vitals();
                    (summary, detail, true)
                }
                _ => return Err("Chọn vật phẩm đúng với tab của Bà Hạt Mít".to_owned()),
            };
            candidate
                .validate()
                .map_err(|error| format!("Không thể cập nhật trang bị: {error}"))?;
            let bag = encode_item_bag_update(&catalog, &candidate)
                .map_err(|error| format!("Không thể cập nhật hành trang: {error}"))?;
            **active = candidate.clone();
            Ok((candidate, bag, summary, detail, inserted))
        })();
        let (updated, bag, summary, detail, inserted) = match result {
            Ok(result) => result,
            Err(reason) => return Self::auto_crystal_result(&reason, ""),
        };
        let mut responses = vec![
            bag,
            encode_currency(&updated, self.client_version(session.id)),
        ];
        if inserted {
            let _ = self.sync_technique_player(&updated);
            responses.extend([
                encode_player_stats(&updated),
                encode_player_hp(&updated),
                encode_player_mp(&updated),
            ]);
        }
        responses.extend(Self::auto_crystal_result(&summary, &detail));
        responses
    }

    fn crystalize_to_target(
        &self,
        player: &mut PlayerSnapshot,
        slot: usize,
        target: i32,
        config: &CombineConfig,
    ) -> Result<(String, String), String> {
        let item = player
            .inventory
            .iter_mut()
            .find(|item| usize::from(item.slot) == slot)
            .ok_or_else(|| "Trang bị không còn trong hành trang".to_owned())?;
        if !self.is_crystalizable_equipment(item) {
            return Err("Trang bị không thể pha lê hóa".to_owned());
        }
        cap_equipment_star_options(&mut item.options);
        let mut star = Self::crystal_star_state(item).1;
        if star >= target {
            return Err(format!("Trang bị đã có {star} lỗ sao"));
        }
        let before_gold = player.gold;
        let before_gems = player.gems;
        let mut attempts = Vec::new();
        let mut total = 0;
        while star < target {
            let (ratio, gold, gem) = config.pha_le_hoa_cost(star);
            let affordable =
                affordable_attempts(player.gold, gold).min(affordable_attempts(player.gems, gem));
            if affordable == 0 {
                break;
            }
            let first_success = roll_attempts_to_success(ratio)
                .map_err(|_| "Không thể gieo tỉ lệ. Hãy thử lại".to_owned())?;
            let count = first_success.min(affordable);
            player.gold -= gold * count;
            player.gems -= gem * count;
            total += count;
            attempts.push(format!("lỗ {}: {count}", star + 1));
            if count < first_success {
                break;
            }
            star += 1;
            set_star_holes(item, star);
        }
        let (_, gold, gem) = config.pha_le_hoa_cost(star);
        let stop = if star >= target {
            "Đạt mốc"
        } else if player.gold < gold {
            "Thiếu vàng"
        } else if player.gems < gem {
            "Thiếu ngọc"
        } else {
            "Đã dừng"
        };
        if total == 0 {
            return Err(format!("{stop} để đập lỗ sao tiếp theo"));
        }
        Ok((
            format!("{stop} · {star}/{target} lỗ · {total} lần"),
            format!(
                "Đã dùng {} vàng và {} ngọc. Số lần theo lỗ: {}.",
                before_gold - player.gold,
                before_gems - player.gems,
                attempts.join(", ")
            ),
        ))
    }

    fn insert_to_target(
        &self,
        player: &mut PlayerSnapshot,
        equipment_slot: usize,
        crystal_slot: usize,
        target: i32,
        config: &CombineConfig,
    ) -> Result<(String, String), String> {
        let equipment = player
            .inventory
            .iter()
            .find(|item| usize::from(item.slot) == equipment_slot)
            .ok_or_else(|| "Trang bị không còn trong hành trang".to_owned())?;
        let (mut star, holes) = Self::crystal_star_state(equipment);
        if star >= target {
            return Err(format!("Trang bị đã ép {star} sao"));
        }
        if target > holes {
            return Err(format!("Trang bị chỉ có {holes} lỗ sao"));
        }
        let before = star;
        let before_gems = player.gems;
        let before_ruby = player.ruby;
        let mut stop = "Đạt mốc".to_owned();
        while star < target {
            if let Err(reason) =
                self.apply_crystal_insert(player, equipment_slot, crystal_slot, config)
            {
                if star == before {
                    return Err(reason);
                }
                stop = reason;
                break;
            }
            star += 1;
        }
        let summary = format!("Đã ép {star}/{target} sao");
        let detail = format!(
            "{stop}. Dùng {} viên, {} ngọc và {} hồng ngọc.",
            star - before,
            before_gems - player.gems,
            before_ruby - player.ruby
        );
        Ok((summary, detail))
    }
}

pub(super) fn affordable_attempts(balance: i64, cost: i64) -> i64 {
    if cost == 0 {
        i64::MAX
    } else {
        balance.max(0) / cost
    }
}

pub(super) fn roll_attempts_to_success(ratio: f32) -> Result<i64, getrandom::Error> {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes)?;
    let unit = ((u64::from_le_bytes(bytes) >> 11) as f64) / ((1_u64 << 53) as f64);
    Ok(attempts_to_success(ratio, unit))
}

// The first success of independent rolls is geometrically distributed.
// One sample per star replaces a potentially large loop of failed rolls.
fn attempts_to_success(ratio: f32, unit: f64) -> i64 {
    let chance = (f64::from(ratio) * 1000.0).round().clamp(1.0, 100_000.0) / 100_000.0;
    if chance == 1.0 {
        return 1;
    }
    ((-unit).ln_1p() / (-chance).ln_1p()).floor() as i64 + 1
}

pub(super) fn set_star_holes(item: &mut ItemStack, star: i32) {
    if let Some(option) = item
        .options
        .iter_mut()
        .find(|option| option.option_id == EQUIPMENT_STAR_COUNT_OPTION_ID)
    {
        option.param = star;
    } else {
        item.options.push(ItemOption {
            option_id: EQUIPMENT_STAR_COUNT_OPTION_ID,
            param: star,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::attempts_to_success;

    #[test]
    fn auto_crystal_geometric_draw_matches_independent_rolls() {
        assert_eq!(attempts_to_success(100.0, 0.999), 1);
        assert_eq!(attempts_to_success(50.0, 0.49), 1);
        assert_eq!(attempts_to_success(50.0, 0.51), 2);
        assert_eq!(attempts_to_success(50.0, 0.99), 7);
        assert!(attempts_to_success(0.25, 0.99) > 1_000);
    }
}
