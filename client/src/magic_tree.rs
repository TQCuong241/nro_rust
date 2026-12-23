use crate::{
    network::NetworkSession,
    protocol::build_magic_tree,
    state::{ActivePanel, GameState, NpcDialog},
};
use nro_protocol::{Message, ProtocolError};
use crate::clock::Instant;
use std::time::Duration;

#[derive(Clone, Debug, Default)]
pub struct MagicTree {
    pub icon_id: i16,
    pub name: String,
    pub position_x: i16,
    pub position_y: i16,
    pub level: u8,
    pub current_peas: i16,
    pub max_peas: i16,
    pub description: String,
    pub seconds: u32,
    pub pea_positions: Vec<(i8, i8)>,
    pub upgrading: bool,
    pub received_at: Option<Instant>,
    refresh_requested_at: Option<Instant>,
}

impl MagicTree {
    pub fn remaining_seconds(&self, now: Instant) -> u32 {
        let elapsed = self.received_at.map_or(0, |received| {
            now.saturating_duration_since(received).as_secs()
        });
        self.seconds
            .saturating_sub(elapsed.min(u64::from(u32::MAX)) as u32)
    }

    pub fn popup_lines(&self, now: Instant) -> [String; 2] {
        if !self.upgrading && self.current_peas == self.max_peas {
            return [
                "Có thể thu hoạch".to_owned(),
                format!("{}/{}", self.current_peas, self.max_peas),
            ];
        }
        let seconds = self.remaining_seconds(now);
        [
            if self.upgrading {
                "Đang nâng cấp".to_owned()
            } else {
                format!("{}/{}", self.current_peas, self.max_peas)
            },
            if seconds >= 3600 {
                format!("{}h{}'", seconds / 3600, seconds % 3600 / 60)
            } else if seconds >= 60 {
                format!("{}'{}s", seconds / 60, seconds % 60)
            } else {
                format!("{seconds}s")
            },
        ]
    }
}

pub fn visible(state: &GameState) -> bool {
    state
        .magic_tree
        .as_ref()
        .is_some_and(|tree| tree.icon_id > 0)
        && state
            .map
            .npcs
            .iter()
            .any(|npc| npc.template_id == 4 && npc.status != 15)
}

pub fn handle_packet(state: &mut GameState, message: &Message) -> Result<(), ProtocolError> {
    let mut reader = message.reader();
    match reader.read_u8()? {
        0 => {
            let icon_id = reader.read_i16()?;
            let name = reader.read_utf()?;
            let position_x = reader.read_i16()?;
            let position_y = reader.read_i16()?;
            let level = reader.read_u8()?;
            let current_peas = reader.read_i16()?;
            let max_peas = reader.read_i16()?.max(0);
            let description = reader.read_utf()?;
            let seconds = reader.read_i32()?.max(0) as u32;
            let count = usize::from(reader.read_u8()?);
            let mut pea_positions = Vec::with_capacity(count);
            for _ in 0..count {
                pea_positions.push((reader.read_i8()?, reader.read_i8()?));
            }
            let upgrading = reader.read_bool()?;
            state.magic_tree = Some(MagicTree {
                icon_id,
                name,
                position_x,
                position_y,
                level,
                current_peas: current_peas.clamp(0, max_peas),
                max_peas,
                description,
                seconds,
                pea_positions,
                upgrading,
                received_at: Some(Instant::now()),
                refresh_requested_at: None,
            });
        }
        1 => {
            let mut options = Vec::new();
            while reader.remaining() > 0 {
                if options.len() >= 128 {
                    return Err(ProtocolError::InvalidFrame(
                        "too many magic tree menu options",
                    ));
                }
                options.push(reader.read_utf()?);
            }
            if state.mod_config.silent_magic_tree_harvest {
                state.mod_config.silent_magic_tree_harvest = false;
            } else {
                state.npc_dialog = Some(NpcDialog {
                    npc_id: 4,
                    say: state
                        .magic_tree
                        .as_ref()
                        .map_or_else(|| "Đậu thần".to_owned(), |tree| tree.name.clone()),
                    options,
                    ..Default::default()
                });
                state.active_panel = ActivePanel::NpcMenu;
            }
        }
        2 => {
            let current_peas = reader.read_i16()?;
            let seconds = reader.read_i32()?.max(0) as u32;
            if let Some(tree) = state.magic_tree.as_mut() {
                tree.current_peas = current_peas.clamp(0, tree.max_peas);
                tree.seconds = seconds;
                tree.received_at = Some(Instant::now());
                tree.refresh_requested_at = None;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn update(state: &mut GameState, network: &mut NetworkSession) {
    update_at(state, network, Instant::now());
}

fn update_at(state: &mut GameState, network: &mut NetworkSession, now: Instant) {
    if state.map.is_loading || !visible(state) {
        return;
    }
    let tree = state.magic_tree.as_mut().unwrap();
    if tree.remaining_seconds(now) > 0 || (!tree.upgrading && tree.current_peas >= tree.max_peas) {
        return;
    }
    if tree.received_at.is_some_and(|received| {
        now.saturating_duration_since(received) < Duration::from_millis(650)
    }) || tree
        .refresh_requested_at
        .is_some_and(|requested| now.saturating_duration_since(requested) < Duration::from_secs(5))
    {
        return;
    }
    tree.refresh_requested_at = Some(now);
    network.send(build_magic_tree(2));
}

#[cfg(test)]
mod tests {
    use super::*;
    use nro_protocol::MessageWriter;

    fn initial_packet() -> Message {
        let mut writer = MessageWriter::new();
        writer.write_u8(0);
        writer.write_i16(378);
        writer.write_utf("Đậu thần cấp 1").unwrap();
        writer.write_i16(320);
        writer.write_i16(192);
        writer.write_u8(1);
        writer.write_i16(5);
        writer.write_i16(5);
        writer.write_utf("Cây lớn sinh nhiều hạt hơn").unwrap();
        writer.write_i32(10);
        writer.write_u8(1);
        writer.write_i8(12);
        writer.write_i8(8);
        writer.write_bool(false);
        writer.into_message(-34)
    }

    #[test]
    fn parses_native_tree_and_harvest_packets_without_local_spending() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        state.player.gems = 100;
        handle_packet(&mut state, &initial_packet()).unwrap();
        let tree = state.magic_tree.as_ref().unwrap();
        assert_eq!(
            (tree.icon_id, tree.level, tree.current_peas, tree.max_peas),
            (378, 1, 5, 5)
        );
        assert_eq!(tree.pea_positions, [(12, 8)]);
        assert_eq!(
            tree.popup_lines(Instant::now()),
            ["Có thể thu hoạch", "5/5"]
        );
        let mut writer = MessageWriter::new();
        writer.write_u8(2);
        writer.write_i16(2);
        writer.write_i32(30);
        handle_packet(&mut state, &writer.into_message(-34)).unwrap();
        assert_eq!(state.magic_tree.as_ref().unwrap().current_peas, 2);
        assert_eq!(state.player.gems, 100);
    }

    #[test]
    fn truncated_tree_packets_leave_the_last_valid_state_intact() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        handle_packet(&mut state, &initial_packet()).unwrap();
        for length in 0..initial_packet().payload.len() {
            let packet = initial_packet();
            assert!(
                handle_packet(
                    &mut state,
                    &Message::new(-34, packet.payload[..length].to_vec())
                )
                .is_err()
            );
            assert_eq!(state.magic_tree.as_ref().unwrap().current_peas, 5);
        }
    }

    #[test]
    fn tree_menu_uses_server_options_and_regular_npc_confirmation() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        let mut writer = MessageWriter::new();
        writer.write_u8(1);
        writer.write_utf("Thu\nhoạch").unwrap();
        writer.write_utf("Nâng cấp").unwrap();
        handle_packet(&mut state, &writer.into_message(-34)).unwrap();
        assert_eq!(state.active_panel, ActivePanel::NpcMenu);
        let dialog = state.npc_dialog.unwrap();
        assert_eq!(dialog.npc_id, 4);
        assert_eq!(dialog.options, ["Thu\nhoạch", "Nâng cấp"]);
    }

    #[test]
    fn expiry_requests_a_bounded_server_refresh_and_never_grows_peas_locally() {
        let mut state = GameState::new("offline".to_owned(), 14445);
        handle_packet(&mut state, &initial_packet()).unwrap();
        state.map.npcs.push(crate::state::NpcEntity {
            template_id: 4,
            ..Default::default()
        });
        let tree = state.magic_tree.as_mut().unwrap();
        tree.current_peas = 2;
        let received = tree.received_at.unwrap();
        let (mut network, packets) = NetworkSession::recording();
        update_at(&mut state, &mut network, received + Duration::from_secs(9));
        assert!(packets.try_recv().is_err());
        update_at(&mut state, &mut network, received + Duration::from_secs(10));
        assert_eq!(packets.try_recv().unwrap(), build_magic_tree(2));
        update_at(&mut state, &mut network, received + Duration::from_secs(11));
        assert!(packets.try_recv().is_err());
        assert_eq!(state.magic_tree.as_ref().unwrap().current_peas, 2);
        state.map.npcs.clear();
        update_at(&mut state, &mut network, received + Duration::from_secs(20));
        assert!(packets.try_recv().is_err());
    }
}
