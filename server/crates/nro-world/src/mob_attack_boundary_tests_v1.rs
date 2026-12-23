use super::*;
use std::{fmt::Write as _, fs};

#[test]
fn mob_attack_cooldown_and_protected_clock_match_actual_original() {
    let source = include_str!("../testdata/mob_attack_boundary_java.tsv");
    let mut capture = String::from("case\treplay_ms\tlast_attack_before\tlast_attack_after\tupdates\n");
    let mut errors = Vec::new();
    let mut cases = 0;
    for row in source.lines().skip(1) {
        let fields = row.split('\t').collect::<Vec<_>>();
        assert_eq!(fields.len(), 16);
        let before = fields[5].parse::<u64>().unwrap();
        let mut clocks = vec![fields[6].parse::<u64>().unwrap(), fields[7].parse().unwrap()];
        clocks.sort_unstable();clocks.dedup();
        for now_ms in clocks {
            let mut zone = Zone::with_content(MapId(0), ZoneId(0), 10, vec![MobState {
                index: 0, template_id: MobTemplateId(19), mob_type: 0, hp: 100, max_hp: 100,
                alive: true, level: 0, elite_level: 0, damage_percent: 100, potential_percent: 0,
                max_potential: 0, position: Position { x: if fields[3] == "far" { 1500 } else { 550 }, y: 300 },
                respawn_at_ms: None,
            }]);
            for (identity, position) in [(101, Position { x: 500, y: 300 }), (102, Position::default())] {
                let mut player = WorldPlayer::new(PlayerId(identity), position, CombatStats {
                    hp: 300, max_hp: 1003, mp: 1207, max_mp: 1207, attack: 0, defense: 0, critical_percent: 0,
                });
                if fields[3] == "protected" { player.refresh_satellite_effect(ItemTemplateId(344), now_ms); }
                zone.players.insert(player.id, player);
            }
            zone.cached_recipients = vec![PlayerId(101), PlayerId(102)];
            zone.mob_ai.get_mut(&0).unwrap().last_attack_at_ms = Some(before);
            let updates = zone.update_mob_attacks(now_ms);
            let actual = zone.mob_ai[&0].last_attack_at_ms.unwrap();
            let due = now_ms - before > 2000;
            let expected = if due { now_ms } else { before };
            if actual != expected || updates.len() != usize::from(due && fields[3] == "near") {
                errors.push(format!("case {} replay_ms={now_ms} expected_clock={expected} actual_clock={actual} complete_updates={updates:?}", fields[0]));
            }
            writeln!(&mut capture, "{}\t{now_ms}\t{before}\t{actual}\t{updates:?}", fields[0]).unwrap();
        }
        cases += 1;
    }
    assert_eq!(cases, 72);
    if let Ok(directory) = std::env::var("NRO_MOB_ATTACK_CAPTURE_DIR") {
        fs::write(std::path::Path::new(&directory).join("native-attack-boundary.tsv"), capture).unwrap();
        fs::write(std::path::Path::new(&directory).join("native-attack-errors.log"), errors.join("\n")).unwrap();
    }
    assert_eq!(errors.len(), 0, "{}", errors.join("\n"));
}
