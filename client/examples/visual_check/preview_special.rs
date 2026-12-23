use cuongbro_client_rust::{
    assets::AssetStore,
    controller::dispatch_server_message,
    display::argument,
    network::NetworkSession,
    special_effects::{CapturedTarget, EffectKind, capture_position},
    state::{GameState, RemotePlayer},
};
use nro_protocol::MessageWriter;
use std::{
    path::Path,
    time::{Duration, Instant},
};

pub struct PreviewSpecial {
    skill: i16,
    pose: u8,
    paint: i8,
    flying: bool,
    summon: bool,
    boss: bool,
    legacy: Option<u8>,
    mount: Option<i16>,
    mount_ground: i16,
    accessory: bool,
    start: u64,
    report: String,
}

impl PreviewSpecial {
    pub fn new(args: &[String]) -> Option<Self> {
        let skill = argument(args, "--special-skill")
            .map(|value| value.parse::<i16>().expect("special skill ID"));
        let legacy = argument(args, "--legacy-boss")
            .map(|value| value.parse::<u8>().expect("legacy boss template"));
        let mount = argument(args, "--mount-check")
            .map(|value| value.parse::<i16>().expect("mount item ID"));
        if let Some(id) = legacy {
            assert!(matches!(id, 70..=72));
        }
        if skill.is_none()
            && legacy.is_none()
            && mount.is_none()
            && !args.iter().any(|value| {
                matches!(
                    value.as_str(),
                    "--appearance-check" | "--summon-check" | "--boss-check" | "--accessory-check"
                )
            })
        {
            return None;
        }
        let skill = skill.unwrap_or(0);
        assert!(matches!(skill, 0 | 24..=26));
        let pose = argument(args, "--special-pose").map_or(1, |value| value.parse().unwrap());
        assert!((1..=4).contains(&pose));
        Some(Self {
            skill,
            pose,
            paint: argument(args, "--special-paint").map_or(1, |value| value.parse().unwrap()),
            flying: args.iter().any(|value| value == "--special-fly"),
            summon: args.iter().any(|value| value == "--summon-check"),
            boss: args.iter().any(|value| value == "--boss-check"),
            legacy,
            mount,
            mount_ground: 0,
            accessory: args.iter().any(|value| value == "--accessory-check"),
            start: 120,
            report: String::new(),
        })
    }

    pub fn step(
        &mut self,
        state: &mut GameState,
        assets: &mut AssetStore,
        net: &mut NetworkSession,
    ) {
        if state.tick == 1 {
            let mob = state
                .map
                .mobs
                .first_mut()
                .expect("special preview needs mobs");
            mob.conditions.immobile = true;
            let (x, y) = (mob.x, mob.y);
            let owner = state.player.id;
            state.player.x = if state.player.dir == 1 {
                (x - 180).max(100)
            } else {
                x + 180
            };
            state.player.y = y;
            state.player.hp = 1000;
            state.player.max_hp = 1000;
            state.player.mp = 1000;
            state.player.max_mp = 1000;
            state.player.stamina = 100;
            state.player.motion.reset(state.player.x, y, true);
            self.mount_ground = y;
            state.camera = Default::default();
            state.remote_players.insert(
                90002,
                RemotePlayer {
                    id: 90002,
                    name: "C# target".into(),
                    head: state.player.head,
                    body: state.player.body,
                    leg: state.player.leg,
                    x: x + 60,
                    y,
                    target_x: x + 60,
                    target_y: y,
                    hp: 1000,
                    max_hp: 1000,
                    dir: -1,
                    status_me: 1,
                    ..Default::default()
                },
            );
            for id in [owner, 90002] {
                let mut writer = MessageWriter::new();
                writer.write_u8(4);
                writer.write_i32(id);
                writer.write_i16(0);
                writer.write_i8(-1);
                dispatch_server_message(state, assets, net, &writer.into_message(127));
                let mut writer = MessageWriter::new();
                writer.write_i32(id);
                writer.write_u8(1);
                writer.write_i16(5000);
                dispatch_server_message(state, assets, net, &writer.into_message(31));
            }
            let mut writer = MessageWriter::new();
            writer.write_u8(0);
            writer.write_i32(90002);
            writer.write_i16(18);
            writer.write_i8(0);
            writer.write_i8(-1);
            writer.write_i16(1);
            writer.write_i8(1);
            dispatch_server_message(state, assets, net, &writer.into_message(-128));
            if self.summon {
                for id in [owner, 90002] {
                    let mut writer = MessageWriter::new();
                    writer.write_u8(0);
                    writer.write_i32(id);
                    writer.write_i16(8);
                    writer.write_i64(500);
                    dispatch_server_message(state, assets, net, &writer.into_message(-95));
                }
            }
            if self.boss {
                let mob = &mut state.map.mobs[0];
                mob.template_id = 83;
                mob.is_boss = true;
                mob.status = 2;
                mob.boss = Some(cuongbro_client_rust::boss::BossControl::new(mob.x, mob.y));
            }
            if let Some(template) = self.legacy {
                let mob = &mut state.map.mobs[0];
                mob.template_id = template;
                mob.is_boss = false;
                mob.boss = None;
                mob.status = 2;
                mob.hp = 10000;
                mob.max_hp = 10000;
                mob.legacy_boss =
                    cuongbro_client_rust::legacy_boss::LegacyBoss::new(template, 0, mob.x, mob.y);
            }
            if self.mount.is_some() {
                let item = state.player.equipment[9].as_ref().expect("equipped mount");
                let template = &state.item_templates[&item.template_id];
                let id = if template.part < 0 {
                    template.id
                } else {
                    template.part.checked_add(30000).expect("mount part ID")
                };
                let remote = state.remote_players.get_mut(&90002).unwrap();
                remote.gender = state.player.gender;
                remote.visuals.mount.set_id(id);
            }
            if self.accessory {
                state.player.bag = 201;
                state.remote_players.get_mut(&90002).unwrap().bag = 202;
            }
        }
        if self.mount.is_some() {
            if state.tick == 120 {
                state.player.x += 100;
                state.remote_players.get_mut(&90002).unwrap().x -= 100;
            }
            if (120..240).contains(&state.tick) {
                state.player.y = self.mount_ground - 96;
                state.player.motion.phase = cuongbro_client_rust::movement::MotionPhase::Flying;
                state.player.motion.vy = 0;
                let player = state.remote_players.get_mut(&90002).unwrap();
                player.y = self.mount_ground - 96;
                player.status_me = 10;
                player.movement.fly_ticks = 0;
                player.movement.vy = 0;
            } else if state.tick == 240 {
                state.player.y = self.mount_ground;
                state
                    .player
                    .motion
                    .reset(state.player.x, self.mount_ground, true);
                let player = state.remote_players.get_mut(&90002).unwrap();
                player.y = self.mount_ground;
                player.status_me = 1;
                player.movement = Default::default();
            }
        }
        if let Some(template) = self.legacy {
            let command = if template == 70 { 101 } else { 102 };
            let action = match (template, state.tick) {
                (70, 120) => Some(0),
                (70, 180) => Some(1),
                (70, 240) => Some(2),
                (71, 120) => Some(5),
                (71, 180) => Some(3),
                (71, 240) => Some(4),
                (72, 120) => Some(1),
                (72, 180) => Some(0),
                (72, 240) => Some(2),
                (70, 360) => Some(9),
                (71, 360) => Some(7),
                (72, 360) => Some(6),
                _ => None,
            };
            if let Some(action) = action {
                let mut writer = MessageWriter::new();
                writer.write_u8(action);
                if template == 71 && action == 5 {
                    writer.write_i16(state.map.mobs[0].x + 60);
                } else if state.tick != 360 {
                    writer.write_u8(1);
                    writer.write_i32(90002);
                    writer.write_i32(125);
                }
                dispatch_server_message(state, assets, net, &writer.into_message(command));
            }
        }
        if self.summon {
            let mut writer = MessageWriter::new();
            match state.tick {
                140 => {
                    writer.write_u8(2);
                    writer.write_i32(state.player.id);
                    writer.write_i32(90002);
                    writer.write_i64(100);
                    writer.write_i64(850);
                }
                200 => {
                    writer.write_u8(3);
                    writer.write_i32(90002);
                    writer.write_i32(i32::from(state.map.mobs[0].index));
                    writer.write_i64(900);
                    writer.write_i64(100);
                }
                280 => {
                    writer.write_u8(6);
                    writer.write_i32(state.player.id);
                }
                350 => {
                    writer.write_u8(7);
                    writer.write_i32(90002);
                }
                _ => {}
            }
            if matches!(state.tick, 140 | 200 | 280 | 350) {
                dispatch_server_message(state, assets, net, &writer.into_message(-95));
            }
        }
        if self.boss {
            let mut writer = MessageWriter::new();
            match state.tick {
                120 => {
                    writer.write_u8(10);
                    writer.write_u8(state.map.mobs[0].index);
                    writer.write_i16(state.map.mobs[0].x + 60);
                    writer.write_i16(-1);
                }
                180 => {
                    writer.write_u8(11);
                    writer.write_u8(state.map.mobs[0].index);
                    writer.write_u8(1);
                    writer.write_i32(90002);
                    writer.write_i32(125);
                    writer.write_i8(1);
                }
                300 => {
                    writer.write_u8(23);
                    writer.write_u8(state.map.mobs[0].index);
                }
                _ => {}
            }
            if matches!(state.tick, 120 | 180 | 300) {
                dispatch_server_message(state, assets, net, &writer.into_message(102));
            }
        }
        if self.skill > 0 && state.tick == self.start {
            let mut writer = MessageWriter::new();
            writer.write_u8(20);
            writer.write_i32(state.player.id);
            writer.write_i16(self.skill);
            writer.write_u8(self.pose);
            writer.write_i8(state.player.dir);
            writer.write_i16(400);
            writer.write_u8(u8::from(self.flying));
            writer.write_i8(self.paint);
            writer.write_i8(0);
            dispatch_server_message(state, assets, net, &writer.into_message(-45));
        }
        if self.skill > 0 && state.tick == self.start + 40 {
            let mob = &state.map.mobs[0];
            let mut writer = MessageWriter::new();
            writer.write_u8(21);
            writer.write_i32(state.player.id);
            writer.write_i16(self.skill);
            writer.write_i16(mob.x);
            writer.write_i16(mob.y);
            writer.write_i16(if self.skill == 26 { 3500 } else { 1500 });
            writer.write_i16(30);
            writer.write_i8(self.paint);
            writer.write_u8(2);
            writer.write_u8(0);
            writer.write_u8(mob.index);
            writer.write_u8(1);
            writer.write_i32(90002);
            writer.write_i8(0);
            dispatch_server_message(state, assets, net, &writer.into_message(-45));
        }
        if self.skill > 0 && state.tick >= self.start {
            let now = Instant::now();
            let fire = state.tick >= self.start + 40;
            let elapsed =
                Duration::from_millis((state.tick - self.start - if fire { 40 } else { 0 }) * 10);
            let millis = if fire {
                if self.skill == 26 { 3500 } else { 1500 }
            } else {
                400
            };
            let until = if elapsed >= Duration::from_millis(millis) {
                now - Duration::from_millis(1)
            } else {
                now + Duration::from_millis(millis) - elapsed
            };
            if let Some(skill) = &mut state.player.visuals.new_skill {
                skill.until = until;
                skill.reset_at = now + Duration::from_secs(10);
            }
            for effect in &mut state.special_effects {
                effect.started = now - elapsed;
                effect.until = until;
            }
        }
        cuongbro_client_rust::input::step_movement(state, net, Default::default(), 0.01);
        let capture = capture_position(state, CapturedTarget::Character(90002));
        if self.summon || self.boss || self.legacy.is_some() || self.mount.is_some() {
            self.report.push_str(&format!(
                "actors frame={} summons={:?} boss={:?} target_hp={}\n",
                state.tick,
                state
                    .summoned_mobs
                    .iter()
                    .map(|(id, summon)| (
                        *id,
                        summon.mob.x,
                        summon.mob.y,
                        summon.mob.status,
                        summon.mob.frame
                    ))
                    .collect::<Vec<_>>(),
                state
                    .map
                    .mobs
                    .first()
                    .filter(|mob| mob.is_boss || mob.legacy_boss.is_some())
                    .map(|mob| (mob.x, mob.y, mob.status, mob.frame)),
                state.remote_players[&90002].hp
            ));
            self.report.push_str(&format!(
                "mount local={:?} remote={:?}\n",
                state.player.visuals.mount, state.remote_players[&90002].visuals.mount
            ));
        }
        self.report.push_str(&format!("frame={} pose={} phase={:?} effects={} named_loaded={} named_pending={} captured={capture:?} beam={:?} bolts={:?} mafuba={:?}\n",state.tick,state.player.motion.frame,state.player.visuals.new_skill.as_ref().map(|skill| (skill.phase,skill.tick)),state.special_effects.len(),assets.frame_images.len(),assets.requested_frame_images.len(),
            state.special_effects.iter().find_map(|effect| if let EffectKind::Beam { width,tail,.. } = effect.kind { Some((width,tail)) } else { None }),
            state.special_effects.iter().find_map(|effect| if let EffectKind::Barrage { bolts,.. } = &effect.kind { Some(bolts.iter().filter(|bolt| bolt.active && !bolt.done).count()) } else { None }),
            state.special_effects.iter().find_map(|effect| if let EffectKind::Mafuba(capture) = &effect.kind { Some((capture.phase,capture.radius,capture.tick)) } else { None })));
    }

    pub fn capture(&self, frame: u64) -> bool {
        frame >= self.start
            && [0, 8, 20, 39, 40, 48, 64, 100, 140, 180, 230, 260, 400]
                .contains(&(frame - self.start))
    }

    pub fn write_report(&self, path: &Path) {
        std::fs::write(path, &self.report).expect("write special diagnostics");
    }
}
