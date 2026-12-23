use crate::{assets::AssetStore, movement::MotionPhase, network::NetworkSession, state::GameState};
use macroquad::prelude::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MountPhase {
    #[default]
    Idle,
    Approaching,
    Riding,
    Leaving,
}

#[derive(Clone, Debug)]
pub struct Mount {
    pub id: i16,
    pub phase: MountPhase,
    pub x: i32,
    pub y: i32,
    pub direction: i8,
    pub frame: usize,
    pub animation_tick: usize,
    pub gender: i8,
    pub(crate) airborne_tick: bool,
    ground_x: i32,
    distance: i32,
    dx: i32,
    dy: i32,
}

impl Default for Mount {
    fn default() -> Self {
        Self {
            id: -1,
            phase: MountPhase::Idle,
            x: 0,
            y: 0,
            direction: 1,
            frame: 0,
            animation_tick: 0,
            gender: 0,
            airborne_tick: false,
            ground_x: 0,
            distance: 0,
            dx: -31,
            dy: -17,
        }
    }
}

impl Mount {
    pub fn reset(&mut self) {
        self.phase = MountPhase::Idle;
        self.airborne_tick = false;
        self.distance = 0;
    }

    pub fn set_id(&mut self, id: i16) {
        if self.id != id {
            self.reset();
            self.id = id;
        }
    }

    pub fn update(
        &mut self,
        x: i32,
        y: i32,
        dir: i8,
        ground: Option<i32>,
        airborne: bool,
        attacking: bool,
        camera_x: i32,
        width: i32,
    ) {
        let armed = std::mem::take(&mut self.airborne_tick);
        let airborne = airborne || armed;
        self.frame = (self.frame + 1) % 8;
        self.animation_tick = if self.animation_tick >= 1000 {
            0
        } else {
            self.animation_tick + 1
        };
        let above_ground = ground.map_or(30 * crate::state::TILE_SIZE, |ground| ground - y);
        if self.id < 0 {
            self.reset();
            return;
        }
        if above_ground <= 20 {
            self.ground_x = x;
        }
        if self.distance < 100 {
            self.distance = (self.ground_x - x).abs();
        }
        let has_travelled = self.distance >= 70 || ground.is_some() && above_ground >= 70;
        if self.phase == MountPhase::Idle && airborne && has_travelled && above_ground > 30 {
            self.phase = MountPhase::Approaching;
            self.direction = dir;
            self.x = if dir < 0 {
                camera_x + width + 50
            } else {
                camera_x - 100
            };
            self.dx = if dir < 0 { -19 } else { -33 };
            self.dy = -17;
            self.frame = 0;
            self.animation_tick = 0;
        }
        match self.phase {
            MountPhase::Approaching => {
                self.y = y;
                let delta = x - self.x;
                if (self.direction < 0 && delta <= -30) || (self.direction == 1 && delta >= 30) {
                    self.x += 30 * i32::from(self.direction);
                } else {
                    self.x = x;
                    self.phase = MountPhase::Riding;
                }
            }
            MountPhase::Riding => {
                self.direction = dir;
                self.dx = if dir < 0 {
                    -19
                } else if self.id == 396 {
                    -38
                } else {
                    -31
                };
                self.dy = if attacking { -15 } else { -17 };
                self.x = x;
                self.y = y;
                if above_ground < 24 {
                    self.phase = MountPhase::Leaving;
                    self.distance = 0;
                }
            }
            MountPhase::Leaving => {
                self.x += 20 * i32::from(self.direction);
                if self.x < camera_x - 100 || self.x > camera_x + width + 50 {
                    self.reset();
                }
            }
            MountPhase::Idle => {}
        }
    }

    fn texture(&self, behind: bool) -> Option<(&'static str, i32, i32)> {
        let vip = matches!(self.id, 349..=351);
        match (self.id, self.gender, behind, vip) {
            (396, _, true, _) => Some(("mainImage/myTexture2dcanhrong", 60, 60)),
            (396, _, false, _) => Some(("mainImage/myTexture2drong", 60, 60)),
            (532, _, _, _) => None,
            (_, 0, false, false) => Some(("mainImage/myTexture2dthucuoi10", 50, 40)),
            (_, 0, false, true) => Some(("mainImage/myTexture2dthucuoi11", 50, 40)),
            (_, 1, true, false) => Some(("mainImage/myTexture2dthucuoi20", 50, 40)),
            (_, 1, true, true) => Some(("mainImage/myTexture2dthucuoi22", 50, 40)),
            (_, 1, false, false) => Some(("mainImage/myTexture2dthucuoi21", 50, 40)),
            (_, 1, false, true) => Some(("mainImage/myTexture2dthucuoi23", 50, 40)),
            (_, 2, true, false) => Some(("mainImage/myTexture2dthucuoi30", 50, 40)),
            (_, 2, true, true) => Some(("mainImage/myTexture2dthucuoi31", 50, 40)),
            _ => None,
        }
    }
}

pub fn tick(state: &mut GameState) {
    let id = state
        .player
        .equipment
        .iter()
        .flatten()
        .filter_map(|entry| state.item_templates.get(&entry.template_id))
        .find(|template| matches!(template.item_type, 23 | 24))
        .map_or(-1, |template| match template.item_type {
            24 if template.gender >= 3 || template.gender == state.player.gender => template.id,
            23 if template.id < 500 => template.id,
            23 if template.part >= 0 => 30_000_i16.checked_add(template.part).unwrap_or(-1),
            _ => -1,
        });
    let arena = matches!(state.map.map_id, 51 | 103 | 112 | 113 | 129 | 130);
    let camera_x = state.camera_x as i32;
    let width = state.camera.logical_width().max(240);
    let ground = state
        .map
        .find_ground_y(i32::from(state.player.x), i32::from(state.player.y));
    let player = &mut state.player;
    let airborne = matches!(
        player.motion.phase,
        MotionPhase::Jumping | MotionPhase::Flying
    ) || player.visuals.mount.airborne_tick;
    player.visuals.mount.set_id(if arena { -1 } else { id });
    player.visuals.mount.gender = player.gender;
    if player.dead || player.visuals.blocks_motion() {
        player.visuals.mount.reset();
    } else {
        player.visuals.mount.update(
            i32::from(player.x),
            i32::from(player.y),
            player.dir,
            ground,
            airborne,
            player.attack_state.is_some(),
            camera_x,
            width,
        );
        if player.visuals.mount.phase == MountPhase::Riding && player.attack_state.is_none() {
            player.motion.frame = usize::from(player.motion.cycle % 15 >= 5);
        }
    }
    for player in state.remote_players.values_mut() {
        let ground = state
            .map
            .find_ground_y(i32::from(player.x), i32::from(player.y));
        player.visuals.mount.gender = player.gender;
        if player.dead || player.visuals.blocks_motion() {
            player.visuals.mount.reset();
        } else {
            player.visuals.mount.update(
                i32::from(player.x),
                i32::from(player.y),
                player.dir,
                ground,
                matches!(player.status_me, 3 | 10),
                player.attack_state.is_some(),
                camera_x,
                width,
            );
            if player.visuals.mount.phase == MountPhase::Riding && player.attack_state.is_none() {
                player.cf = usize::from(player.cycle % 15 >= 5);
            }
        }
    }
}

pub fn draw(
    state: &GameState,
    assets: &mut AssetStore,
    net: &mut NetworkSession,
    id: i32,
    behind: bool,
) {
    if crate::special_effects::capture_position(
        state,
        crate::special_effects::CapturedTarget::Character(id),
    )
    .is_some()
    {
        return;
    }
    let (visuals, local, fly_bob_y) = if id == state.player.id {
        (&state.player.visuals, true, state.player.motion.fly_bob_y)
    } else if let Some(player) = state.remote_players.get(&id) {
        (&player.visuals, false, player.movement.fly_bob_y)
    } else {
        return;
    };
    let mount = &visuals.mount;
    if mount.phase == MountPhase::Idle {
        if mount.id >= 30_000 {
            assets.request_frame_image(
                &format!("mount_{}_{}", mount.id - 30_000, u8::from(!behind)),
                net,
            );
        }
        return;
    }
    let camera = crate::render::actor_layer_camera(state);
    let (x, y) = (
        mount.x as f32 - camera.x,
        (mount.y + i32::from(fly_bob_y)) as f32 - camera.y,
    );
    if mount.id >= 30000 {
        crate::render::draw_frame_image(
            assets,
            net,
            &format!("mount_{}_{}", mount.id - 30000, u8::from(!behind)),
            mount.animation_tick / 2,
            x,
            y,
            mount.direction == 1,
            false,
        );
    } else if mount.id == 532 {
        if !behind {
            const MOVE: [usize; 15] = [1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 2, 2, 2];
            crate::render::draw_mob_sprite(
                assets,
                net,
                50,
                1,
                5,
                state.simulation_tick,
                MOVE[mount.animation_tick % MOVE.len()],
                x - 8.0 * f32::from(mount.direction),
                y + 35.0,
                mount.direction != 1,
            );
        }
    } else if local || mount.phase == MountPhase::Riding || mount.id == 396 {
        if let Some((name, width, height)) = mount.texture(behind) {
            if let Some(image) = assets.game_texture(name) {
                let frame = [0, 0, 1, 1, 2, 2, 1, 1][mount.frame];
                let zoom = f32::from(image.zoom);
                draw_texture_ex(
                    &image.texture,
                    x + mount.dx as f32,
                    y + mount.dy as f32,
                    WHITE,
                    DrawTextureParams {
                        source: Some(Rect::new(
                            0.0,
                            (frame * height) as f32 * zoom,
                            width as f32 * zoom,
                            height as f32 * zoom,
                        )),
                        dest_size: Some(vec2(width as f32, height as f32)),
                        flip_x: mount.direction == 1,
                        ..Default::default()
                    },
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "mounts_tests.rs"]
mod tests;
