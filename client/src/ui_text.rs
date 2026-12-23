use macroquad::{
    prelude::{Color, WHITE, get_internal_gl, screen_dpi_scale},
    text::{self, TextDimensions},
    window::miniquad::Backend,
};
use std::{cell::RefCell, collections::HashSet};

pub struct Font {
    inner: text::Font,
    cached: RefCell<HashSet<(char, u16)>>,
}

/// Text uses a single raster size so the UI can scale smoothly with the viewport.
pub(crate) const FONT_RASTER_PX: u16 = 28;

impl Font {
    pub(crate) fn new(inner: text::Font) -> Self {
        let font = Self {
            inner,
            cached: RefCell::new(HashSet::new()),
        };
        // Prime the normal UI alphabet before the font is used by a draw call.
        let common_text: String = (0x20..=0x7e)
            .chain(0xc0..=0xff)
            .chain(0x1ea0..=0x1ef9)
            .filter_map(char::from_u32)
            .chain("ĂăĐđĨĩŨũƠơƯư–—…•→←↑↓✓×".chars())
            .collect();
        font.prepare(&common_text, FONT_RASTER_PX);
        font
    }

    fn prepare(&self, value: &str, font_size: u16) {
        let raster_size = (f32::from(font_size) * screen_dpi_scale()).ceil() as u16;
        let mut cached = self.cached.borrow_mut();
        let missing: Vec<_> = value
            .chars()
            .filter(|&ch| cached.insert((ch, raster_size)))
            .collect();
        if !missing.is_empty() {
            // Macroquad can replace the atlas texture after adding a glyph.
            // Flush queued geometry before caching the entire text run.
            // SAFETY: this runs on the render thread with the graphics context active.
            unsafe {
                let mut gl = get_internal_gl();
                gl.flush();
                if matches!(gl.quad_context.info().backend, Backend::OpenGl) {
                    // Miniquad's OpenGL commit clears cached bindings. If OpenGL
                    // reuses the old atlas ID, the new texture still gets bound.
                    gl.quad_context.commit_frame();
                }
            }
            self.inner.populate_font_cache(&missing, raster_size);
        }
    }
}

thread_local! {
    static DEFAULT_FONT: Font = Font::new(text::get_default_font());
}

fn with_prepared_font<R>(
    font: Option<&Font>,
    value: &str,
    size: u16,
    use_font: impl FnOnce(&text::Font) -> R,
) -> R {
    let prepare = |font: &Font| {
        font.prepare(value, size);
        use_font(&font.inner)
    };
    match font {
        Some(font) => prepare(font),
        None => DEFAULT_FONT.with(prepare),
    }
}

pub(crate) fn measure_text(
    value: impl AsRef<str>,
    font: Option<&Font>,
    font_size: u16,
    font_scale: f32,
) -> TextDimensions {
    let value = value.as_ref();
    with_prepared_font(font, value, font_size, |font| {
        text::measure_text(value, Some(font), font_size, font_scale)
    })
}

pub(crate) struct TextParams<'a> {
    pub font: Option<&'a Font>,
    pub font_size: u16,
    pub font_scale: f32,
    pub color: Color,
}

impl Default for TextParams<'_> {
    fn default() -> Self {
        Self {
            font: None,
            font_size: 20,
            font_scale: 1.0,
            color: WHITE,
        }
    }
}

pub(crate) fn draw_text_ex(
    value: impl AsRef<str>,
    x: f32,
    y: f32,
    params: TextParams<'_>,
) -> TextDimensions {
    let value = value.as_ref();
    with_prepared_font(params.font, value, params.font_size, |font| {
        text::draw_text_ex(
            value,
            x,
            y,
            text::TextParams {
                font: Some(font),
                font_size: params.font_size,
                font_scale: params.font_scale,
                color: params.color,
                ..Default::default()
            },
        )
    })
}
