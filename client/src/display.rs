use macroquad::prelude::*;

pub const DEFAULT_WINDOW_WIDTH: i32 = 1024;
pub const DEFAULT_WINDOW_HEIGHT: i32 = 600;

#[derive(Clone, Copy, Debug)]
pub struct DisplayOptions {
    pub width: i32,
    pub height: i32,
    pub fullscreen: bool,
    pub ui_scale: f32,
    pub vsync: bool,
    pub zoom: Option<u8>,
    pub show_fps: bool,
}

impl DisplayOptions {
    pub fn from_args(args: &[String]) -> Self {
        let dimension = |name, default| {
            argument(args, name)
                .and_then(|value| value.parse::<i32>().ok())
                .filter(|value| (240..=7680).contains(value))
                .unwrap_or(default)
        };
        let ui_scale = argument(args, "--ui-scale")
            .and_then(|value| value.parse::<f32>().ok())
            .filter(|value| value.is_finite())
            .unwrap_or(1.0)
            .clamp(0.75, 2.0);
        Self {
            width: dimension("--width", DEFAULT_WINDOW_WIDTH),
            height: dimension("--height", DEFAULT_WINDOW_HEIGHT),
            fullscreen: args.iter().any(|arg| arg == "--fullscreen"),
            ui_scale,
            vsync: args.iter().any(|arg| arg == "--vsync")
                && !args.iter().any(|arg| arg == "--no-vsync"),
            zoom: argument(args, "--zoom")
                .and_then(|value| value.parse::<u8>().ok())
                .filter(|value| (1..=4).contains(value)),
            show_fps: args.iter().any(|arg| arg == "--show-fps")
                && !args.iter().any(|arg| arg == "--hide-fps"),
        }
    }

    pub fn window_conf(self, title: &str) -> Conf {
        let mut conf = Conf {
            window_title: title.to_owned(),
            window_width: self.width,
            window_height: self.height,
            window_resizable: true,
            fullscreen: self.fullscreen,
            high_dpi: true,
            sample_count: 1,
            ..Default::default()
        };
        conf.platform.swap_interval = Some(i32::from(self.vsync));
        conf
    }

    pub fn handle_shortcuts(&mut self, show_fps: &mut bool) -> Option<String> {
        let mut feedback = None;
        if is_key_pressed(KeyCode::F9) {
            *show_fps = !*show_fps;
            feedback = Some(format!(
                "Hiển thị FPS: {}",
                if *show_fps { "[Bật]" } else { "[Tắt]" }
            ));
        }
        if is_key_pressed(KeyCode::F11) {
            self.fullscreen = !self.fullscreen;
            set_fullscreen(self.fullscreen);
        }
        if decrease_ui_scale_pressed() {
            self.ui_scale = (self.ui_scale - 0.1).max(0.75);
            feedback = Some(format!(
                "Tỉ lệ giao diện: {}%",
                (self.ui_scale * 100.0).round() as i32
            ));
        }
        if is_key_pressed(KeyCode::F7) {
            self.ui_scale = (self.ui_scale + 0.1).min(2.0);
            feedback = Some(format!(
                "Tỉ lệ giao diện: {}%",
                (self.ui_scale * 100.0).round() as i32
            ));
        }
        if is_key_pressed(KeyCode::F8) {
            self.ui_scale = 1.0;
            feedback = Some("Tỉ lệ giao diện: 100% (Mặc định)".to_owned());
        }
        feedback
    }

    pub fn resource_zoom(self, width: f32, height: f32) -> u8 {
        self.zoom.unwrap_or_else(|| native_zoom(width, height))
    }
}

pub(crate) fn decrease_ui_scale_pressed() -> bool {
    is_key_pressed(KeyCode::F6)
        && (is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift))
}

pub fn argument<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].as_str())
}

pub fn native_zoom(width: f32, height: f32) -> u8 {
    if width * height < 480_000.0 { 1 } else { 2 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc_defaults_and_legacy_size_are_available() {
        let default = DisplayOptions::from_args(&[]);
        assert_eq!((default.width, default.height), (1024, 600));
        assert!(!default.vsync);
        assert!(!default.show_fps);
        assert!(default.window_conf("test").high_dpi);
        assert_eq!(default.resource_zoom(1280.0, 720.0), 2);
        assert_eq!(default.resource_zoom(1024.0, 600.0), 2);
        assert_eq!(default.resource_zoom(720.0, 320.0), 1);
        assert_eq!(default.resource_zoom(800.0, 600.0), 2);
        assert_eq!(default.resource_zoom(1920.0, 1080.0), 2);
        let args = ["--width", "1024", "--height", "600", "--ui-scale", "1.25"].map(str::to_owned);
        let legacy = DisplayOptions::from_args(&args);
        assert_eq!((legacy.width, legacy.height), (1024, 600));
        assert_eq!(legacy.ui_scale, 1.25);
    }

    #[test]
    fn fps_is_opt_in_and_can_still_be_hidden_explicitly() {
        assert!(!DisplayOptions::from_args(&[]).show_fps);
        assert!(DisplayOptions::from_args(&["--show-fps".to_owned()]).show_fps);
        assert!(
            !DisplayOptions::from_args(&["--show-fps".to_owned(), "--hide-fps".to_owned()])
                .show_fps
        );
    }

    #[test]
    fn invalid_dimensions_and_nonfinite_scale_fall_back_safely() {
        let args = ["--width", "-1", "--height", "999999", "--ui-scale", "NaN"].map(str::to_owned);
        let options = DisplayOptions::from_args(&args);
        assert_eq!((options.width, options.height), (1024, 600));
        assert_eq!(options.ui_scale, 1.0);
    }

    #[test]
    fn vsync_and_native_resource_zoom_can_be_selected_explicitly() {
        let args = ["--vsync", "--zoom", "2"].map(str::to_owned);
        let options = DisplayOptions::from_args(&args);
        assert!(options.vsync);
        assert_eq!(options.resource_zoom(1280.0, 720.0), 2);
        let mut args = args.to_vec();
        args.push("--no-vsync".to_owned());
        assert!(!DisplayOptions::from_args(&args).vsync);
    }
}
