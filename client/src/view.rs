use macroquad::prelude::{
    Camera2D, Rect, Vec2, mouse_position, screen_dpi_scale, screen_height, screen_width, vec2,
};

pub fn viewport_pixels() -> Vec2 {
    vec2(screen_width(), screen_height()) * screen_dpi_scale()
}

pub fn pointer_pixels() -> Vec2 {
    let (mouse_x, mouse_y) = mouse_position();
    vec2(mouse_x, mouse_y) * screen_dpi_scale()
}

pub fn snap_to_pixel(point: Vec2, scale: f32) -> Vec2 {
    (point * scale).round() / scale
}

/// A safe rectangle for UI geometry in framebuffer pixels. The world camera
/// still uses the whole framebuffer.
pub(crate) fn safe_ui_rect(viewport: Vec2, insets: [u16; 4]) -> Rect {
    let [left, top, right, bottom] = insets.map(f32::from);
    let width = viewport.x - left - right;
    let height = viewport.y - top - bottom;
    // Ignore stale insets while Android rotates or recreates its surface.
    if width <= 0.0 || height <= 0.0 {
        return Rect::new(0.0, 0.0, viewport.x, viewport.y);
    }
    Rect::new(left, top, width, height)
}

pub fn top_left_camera(width: f32, height: f32) -> Camera2D {
    Camera2D {
        target: vec2(width * 0.5, height * 0.5),
        zoom: vec2(2.0 / width, 2.0 / height),
        ..Default::default()
    }
}

#[derive(Clone, Debug, Default)]
pub struct LegacyCamera {
    width: i32,
    height: i32,
    map_width: i32,
    map_height: i32,
    x: i32,
    y: i32,
    target_x: i32,
    target_y: i32,
    residual_x: i32,
    residual_y: i32,
    previous_x: i32,
    previous_y: i32,
    manual_drag: bool,
    initialized: bool,
}

impl LegacyCamera {
    pub fn logical_width(&self) -> i32 {
        self.width
    }

    pub fn configure(
        &mut self,
        view: WorldView,
        map_size: Vec2,
        player_x: i16,
        player_y: i16,
        direction: i8,
    ) {
        let dimensions = (
            view.width as i32,
            view.height as i32,
            map_size.x as i32,
            map_size.y as i32,
        );
        if self.initialized
            && dimensions == (self.width, self.height, self.map_width, self.map_height)
        {
            return;
        }
        (self.width, self.height, self.map_width, self.map_height) = dimensions;
        self.x = i32::from(player_x) - self.width / 2 + self.width / 6 * i32::from(direction);
        self.y = i32::from(player_y) - self.height * 2 / 3;
        self.clamp();
        self.target_x = self.x;
        self.target_y = self.y;
        self.previous_x = self.x;
        self.previous_y = self.y;
        self.residual_x = 0;
        self.residual_y = 0;
        self.manual_drag = false;
        self.initialized = true;
    }

    fn clamp(&mut self) {
        let max_x = (self.map_width - 24 - self.width).max(24);
        let max_y = (self.map_height - 24 - self.height).max(0);
        self.x = self.x.clamp(24, max_x);
        self.y = self.y.clamp(0, max_y);
    }

    /// Port of `GameScr.checkDrag` (`Game1/GameScr.cs:3721-3768`).
    pub fn drag_by(&mut self, dx: i32, dy: i32) {
        if !self.initialized {
            return;
        }
        self.set_drag_position(self.x - dx, self.y - dy);
    }

    pub fn set_drag_position(&mut self, x: i32, y: i32) {
        if !self.initialized {
            return;
        }
        self.manual_drag = true;
        self.x = x;
        self.y = y;
        self.clamp();
        self.target_x = self.x;
        self.target_y = self.y;
        self.previous_x = self.x;
        self.previous_y = self.y;
        self.residual_x = 0;
        self.residual_y = 0;
    }

    pub fn set_manual_drag(&mut self, dragging: bool) {
        self.manual_drag = dragging;
    }

    pub fn advance(&mut self, player_x: i16, player_y: i16) {
        if !self.initialized {
            return;
        }
        self.previous_x = self.x;
        self.previous_y = self.y;
        if self.manual_drag {
            self.target_x = self.x;
            self.target_y = self.y;
            return;
        }
        self.residual_x += (self.target_x - self.x) << 2;
        self.residual_y += (self.target_y - self.y) << 2;
        self.x += self.residual_x >> 4;
        self.y += self.residual_y >> 4;
        self.residual_x &= 15;
        self.residual_y &= 15;
        self.clamp();
        self.target_x = i32::from(player_x) - self.width / 2;
        self.target_y = i32::from(player_y) - self.height * 2 / 3;
    }

    pub fn render_position(&self, alpha: f32) -> Vec2 {
        let alpha = alpha.clamp(0.0, 1.0);
        vec2(
            self.previous_x as f32 + (self.x - self.previous_x) as f32 * alpha,
            self.previous_y as f32 + (self.y - self.previous_y) as f32 * alpha,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WorldView {
    pub scale: f32,
    pub width: f32,
    pub height: f32,
}

impl WorldView {
    pub fn new(width: f32, height: f32, zoom_level: u8) -> Self {
        let scale = f32::from(zoom_level.max(1));
        Self {
            scale,
            width: width / scale,
            height: height / scale,
        }
    }

    /// Picks a sharp server resource zoom (`x2`/`x3`) for Android displays while
    /// sticking to zoom tiers with full tile-set coverage.
    #[must_use]
    pub fn android_resource_zoom(pixel_width: f32, pixel_height: f32) -> u8 {
        if pixel_width.min(pixel_height) >= 640.0 {
            3
        } else {
            2
        }
    }

    /// Computes a larger, phone-friendly world zoom targeting ~235 logical world px
    /// vertically (classic Ngọc Rồng Mobile proportion, ~50% larger than 360px-tall
    /// views on 720p/1080p phones) while keeping >= 380 world px horizontally on tablets.
    #[must_use]
    pub fn mobile_auto(width: f32, height: f32, zoom_level: u8) -> Self {
        let base = f32::from(zoom_level.max(1));
        let target = (height / 235.0).min(width / 380.0);
        let scale = target.max(base).clamp(1.0, 8.0);
        Self {
            scale,
            width: width / scale,
            height: height / scale,
        }
    }

    /// Uses `mobile_auto` on Android so the game map and characters stay large and
    /// readable on handheld screens, and exact integer `new` on desktop PC.
    #[must_use]
    pub fn for_platform(width: f32, height: f32, zoom_level: u8) -> Self {
        if cfg!(target_os = "android") {
            Self::mobile_auto(width, height, zoom_level)
        } else {
            Self::new(width, height, zoom_level)
        }
    }

    pub fn camera_target(self, player: Vec2, map_size: Vec2) -> Vec2 {
        vec2(
            (player.x - (self.width as i32 / 2) as f32)
                .max(24.0)
                .min(map_size.x - 24.0 - self.width),
            (player.y - (self.height as i32 * 2 / 3) as f32)
                .max(0.0)
                .min(map_size.y - 24.0 - self.height),
        )
    }

    pub fn screen_to_world(self, point: Vec2, camera: Vec2) -> Vec2 {
        point / self.scale + camera
    }
}

#[derive(Clone, Copy, Debug)]
pub struct UiView {
    pub scale: f32,
    pub width: f32,
    pub height: f32,
}

impl UiView {
    pub fn new(width: f32, height: f32) -> Self {
        Self::with_scale(width, height, 1.0)
    }

    pub fn with_scale(width: f32, height: f32, ui_scale: f32) -> Self {
        let fit = (width / 800.0).min(height / 480.0).max(0.1);
        let preference = if ui_scale.is_finite() {
            ui_scale.clamp(0.75, 3.5)
        } else {
            1.0
        };
        let scale = preference.min(fit);
        Self {
            scale,
            width: width / scale,
            height: height / scale,
        }
    }

    /// Computes a comfortable thumb-friendly UI scale for high-DPI Android phones
    /// targeting ~490 logical px height while guaranteeing 640x420 panels fit cleanly.
    #[must_use]
    pub fn android_auto_ui_scale(pixel_width: f32, pixel_height: f32) -> f32 {
        let fit = (pixel_width / 800.0).min(pixel_height / 480.0).max(0.75);
        let target = (pixel_height / 490.0).min(pixel_width / 840.0);
        target.min(fit).clamp(1.0, 3.5)
    }

    pub fn screen_to_ui(self, point: Vec2) -> Vec2 {
        point / self.scale
    }

    pub fn panel(self) -> Rect {
        Rect::new(
            (self.width - 640.0) * 0.5,
            (self.height - 420.0) * 0.5,
            640.0,
            420.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::native_zoom;

    #[test]
    fn screen_camera_keeps_top_left_origin_and_sprites_upright() {
        use macroquad::{camera::Camera, math::vec3};
        let camera = top_left_camera(512.0, 300.0);
        let top_left = camera.matrix().transform_point3(vec3(0.0, 0.0, 0.0));
        let bottom_right = camera.matrix().transform_point3(vec3(512.0, 300.0, 0.0));
        assert!((top_left.x + 1.0).abs() < 0.001 && (top_left.y - 1.0).abs() < 0.001);
        assert!((bottom_right.x - 1.0).abs() < 0.001 && (bottom_right.y + 1.0).abs() < 0.001);
    }

    #[test]
    fn zoom_two_uses_original_client_logical_coordinates() {
        let view = WorldView::new(1024.0, 600.0, 2);
        assert_eq!((view.width, view.height), (512.0, 300.0));
        assert_eq!(
            view.screen_to_world(vec2(240.0, 300.0), vec2(100.0, 200.0)),
            vec2(220.0, 350.0)
        );
    }

    #[test]
    fn camera_stays_inside_map_at_edges_and_on_resize() {
        for size in [
            vec2(640.0, 360.0),
            vec2(1024.0, 600.0),
            vec2(1920.0, 1080.0),
        ] {
            let view = WorldView::new(size.x, size.y, 2);
            let camera = view.camera_target(vec2(768.0, 528.0), vec2(768.0, 528.0));
            assert_eq!(camera.x + view.width, 744.0);
            assert_eq!(camera.y + view.height, 504.0);
        }
    }

    #[test]
    fn panels_and_pointer_hitboxes_fit_small_windows() {
        for size in [vec2(640.0, 360.0), vec2(800.0, 450.0), vec2(1024.0, 600.0)] {
            let view = UiView::new(size.x, size.y);
            let panel = view.panel();
            assert!(panel.x >= 0.0 && panel.y >= 0.0);
            assert!(panel.right() <= view.width && panel.bottom() <= view.height);
            let point = vec2(panel.x + 20.0, panel.y + 30.0);
            assert!((view.screen_to_ui(point * view.scale) - point).length() < 0.001);
        }
    }

    #[test]
    fn ui_scale_stays_continuous_at_the_world_zoom_threshold() {
        let below = UiView::new(799.0, 600.0);
        let above = UiView::new(800.0, 600.0);
        assert_eq!(native_zoom(799.0, 600.0), 1);
        assert_eq!(native_zoom(800.0, 600.0), 2);
        assert!((above.scale - below.scale).abs() < 0.002);
        assert_eq!(UiView::new(640.0, 360.0).scale, 0.75);
    }

    #[test]
    fn large_pc_windows_use_native_integer_world_zoom_and_matching_ui() {
        for size in [
            vec2(1280.0, 720.0),
            vec2(1920.0, 1080.0),
            vec2(3840.0, 2160.0),
        ] {
            let zoom = native_zoom(size.x, size.y);
            let world = WorldView::new(size.x, size.y, zoom);
            let ui = UiView::new(size.x, size.y);
            assert_eq!(ui.scale, 1.0);
            assert_eq!(world.scale.fract(), 0.0);
            assert!((world.scale - 2.0 * ui.scale).abs() < 0.001);
            let point = vec2(150.0, 80.0);
            assert!((ui.screen_to_ui(point * ui.scale) - point).length() < 0.001);
            assert!(
                (world.screen_to_world(point * world.scale, Vec2::ZERO) - point).length() < 0.001
            );
        }
    }

    #[test]
    fn resizing_does_not_stretch_world_textures_by_fractional_factors() {
        for size in [
            vec2(1024.0, 600.0),
            vec2(1280.0, 720.0),
            vec2(1366.0, 768.0),
        ] {
            let view = WorldView::new(size.x, size.y, 2);
            assert_eq!(view.scale, 2.0);
            let snapped = snap_to_pixel(vec2(10.2, 19.8), view.scale) * view.scale;
            assert_eq!(snapped.x.fract(), 0.0);
            assert_eq!(snapped.y.fract(), 0.0);
        }
    }

    #[test]
    fn high_dpi_pointer_matches_framebuffer_camera_coordinates() {
        for dpi in [1.0, 1.25, 1.5, 2.0] {
            let pixels = vec2(1280.0, 720.0) * dpi;
            let zoom = native_zoom(pixels.x, pixels.y);
            let ui = UiView::new(pixels.x, pixels.y);
            let button = vec2(50.0, 40.0);
            let logical_mouse = button * ui.scale / dpi;
            assert!((ui.screen_to_ui(logical_mouse * dpi) - button).length() < 0.001);
            let world = WorldView::new(pixels.x, pixels.y, zoom);
            let logical_mouse = button * world.scale / dpi;
            assert!(
                (world.screen_to_world(logical_mouse * dpi, Vec2::ZERO) - button).length() < 0.001
            );
        }
    }

    #[test]
    fn manual_ui_zoom_keeps_panels_inside_the_window() {
        for size in [vec2(640.0, 360.0), vec2(1024.0, 600.0), vec2(1280.0, 720.0)] {
            for scale in [0.75, 1.0, 1.5, 2.0] {
                let view = UiView::with_scale(size.x, size.y, scale);
                let panel = view.panel();
                assert!(panel.x >= 0.0 && panel.y >= 0.0);
                assert!(panel.right() <= view.width && panel.bottom() <= view.height);
            }
        }
    }

    #[test]
    fn legacy_camera_keeps_bit_shift_residuals_and_original_lookahead() {
        let mut camera = LegacyCamera::default();
        camera.configure(
            WorldView::new(1024.0, 600.0, 2),
            vec2(4800.0, 2400.0),
            750,
            600,
            1,
        );
        assert_eq!(camera.render_position(1.0), vec2(579.0, 400.0));
        for expected_x in [579.0, 557.0, 542.0, 530.0] {
            camera.advance(750, 600);
            assert_eq!(camera.render_position(1.0), vec2(expected_x, 400.0));
        }
    }

    #[test]
    fn mouse_drag_pans_camera_and_glides_back_after_release() {
        let mut camera = LegacyCamera::default();
        let view = WorldView::new(1024.0, 600.0, 2);
        camera.configure(view, vec2(2000.0, 1200.0), 800, 600, 1);
        let initial = camera.render_position(1.0);
        camera.drag_by(-100, 40);
        let dragged = camera.render_position(1.0);
        assert_eq!(dragged, vec2(initial.x + 100.0, initial.y - 40.0));
        // While still dragging, advance keeps camera held where dragged
        camera.advance(800, 600);
        assert_eq!(camera.render_position(1.0), dragged);
        // After releasing drag, advance smoothly returns toward the player
        camera.set_manual_drag(false);
        camera.advance(800, 600);
        camera.advance(800, 600);
        let returned = camera.render_position(1.0);
        assert!(returned.x < dragged.x);
    }

    #[test]
    fn android_auto_ui_scale_keeps_phones_large_and_panels_in_bounds() {
        for size in [
            vec2(1600.0, 720.0),
            vec2(1920.0, 1080.0),
            vec2(2340.0, 1080.0),
            vec2(2400.0, 1080.0),
            vec2(3200.0, 1440.0),
            vec2(2400.0, 540.0),
        ] {
            let scale = UiView::android_auto_ui_scale(size.x, size.y);
            let view = UiView::with_scale(size.x, size.y, scale);
            assert!(
                view.height <= 500.0,
                "expected comfortable mobile UI height on {size:?}, got {}",
                view.height
            );
            let panel = view.panel();
            assert!(panel.x >= 0.0 && panel.y >= 0.0);
            assert!(panel.right() <= view.width && panel.bottom() <= view.height);
        }
        // On a 2400x1080 phone, UI should scale up >2x instead of staying at 1.0
        assert!(UiView::android_auto_ui_scale(2400.0, 1080.0) > 2.1);
    }

    #[test]
    fn mobile_auto_world_view_makes_phone_maps_larger_and_consistent() {
        for size in [
            vec2(1280.0, 720.0),
            vec2(1600.0, 720.0),
            vec2(1920.0, 1080.0),
            vec2(2340.0, 1080.0),
            vec2(2400.0, 1080.0),
            vec2(2712.0, 1220.0),
            vec2(3200.0, 1440.0),
        ] {
            let rz = WorldView::android_resource_zoom(size.x, size.y);
            assert_eq!(rz, 3);
            let world = WorldView::mobile_auto(size.x, size.y, rz);
            // Every phone resolution should show a much larger map (~235 world px tall
            // instead of 360-480 world px tall) while keeping ample horizontal view.
            assert!(
                (world.height - 235.0).abs() <= 2.0,
                "expected ~235 world height on {size:?}, got {}",
                world.height
            );
            assert!(
                world.width >= 380.0,
                "expected >= 380 world width on {size:?}, got {}",
                world.width
            );
        }
        // Square/4:3 tablet stays >= 380 world px wide instead of cropping horizontally.
        let tablet = WorldView::mobile_auto(2048.0, 1536.0, 3);
        assert!(tablet.width >= 379.5 && tablet.height <= 300.0);
    }
}
