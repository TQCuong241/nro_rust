use macroquad::prelude::{Rect, TouchPhase, Vec2};
use std::cell::Cell;

use crate::{protocol, state::ItemEntry, view::UiView};

pub(super) fn native_money(value: i64) -> String {
    native_money_at_precision(value, 2)
}

pub(super) fn native_money_at_precision(value: i64, precision: u8) -> String {
    let amount = value.unsigned_abs();
    let (divisor, suffix) = match amount {
        1_000_000_000.. => (1_000_000_000, "b"),
        1_000_000.. => (1_000_000, "m"),
        1_000.. => (1_000, "k"),
        _ => return value.to_string(),
    };
    let sign = if value < 0 { "-" } else { "" };
    let fraction = amount % divisor / (divisor / 100);
    let fraction = match precision {
        0 => 0,
        1 => fraction / 10 * 10,
        _ => fraction,
    };
    format!("{sign}{}{suffix}", decimal(amount / divisor, fraction))
}

pub(super) fn native_stat(value: i64) -> String {
    crate::state::format_wide_compact(value, "Tỉ")
}

fn decimal(whole: u64, fraction: u64) -> String {
    format!("{whole}{}", decimal_fraction(fraction))
}

fn decimal_fraction(fraction: u64) -> String {
    match fraction {
        0 => String::new(),
        fraction if fraction % 10 == 0 => format!(",{}", fraction / 10),
        fraction => format!(",{fraction:02}"),
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SidebarLayout {
    pub bounds: Rect,
    pub header: Rect,
    pub tabs: [Rect; 5],
    pub content: Rect,
    pub footer: Rect,
    pub close: Rect,
    pub unit: f32,
}

impl SidebarLayout {
    pub fn new(view: UiView) -> Self {
        let unit = 1.0;
        let width = 350.0;
        let header = Rect::new(0.0, 0.0, width - 4.0, 100.0);
        let tab_step = width / 5.0 - 2.0;
        let tabs = std::array::from_fn(|index| {
            Rect::new(5.0 + index as f32 * tab_step, 104.0, tab_step - 2.0, 40.0)
        });
        let footer = Rect::new(2.0, view.height - 30.0, width - 4.0, 28.0);
        Self {
            bounds: Rect::new(0.0, 0.0, width, view.height),
            header,
            tabs,
            content: Rect::new(4.0, 150.0, width - 8.0, view.height - 182.0),
            footer,
            close: Rect::new(width - 40.0, 8.0, 34.0, 34.0),
            unit,
        }
    }

    pub fn capsule(view: UiView) -> Self {
        let mut layout = Self::new(view);
        layout.header.h = 84.0;
        for tab in &mut layout.tabs {
            tab.y = 88.0;
            tab.h = 34.0;
        }
        layout.content.y = 128.0;
        layout.content.h = layout.footer.y - layout.content.y - 2.0;
        layout
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ContextMenuLayout {
    pub detail: Rect,
    pub strip: Rect,
    pub content_width: f32,
    pub glossy_buttons: bool,
    pub single_click: bool,
    button_step: f32,
    button_size: Vec2,
}

impl ContextMenuLayout {
    /// A single row of evenly spaced skill actions, fitted to the dialog.
    pub fn skill_dialog(detail: Rect, strip: Rect, count: usize, gap: f32) -> Self {
        let step = (strip.w - 4.0 + gap) / count.max(1) as f32;
        Self {
            detail,
            strip,
            content_width: strip.w,
            glossy_buttons: true,
            single_click: true,
            button_step: step,
            button_size: Vec2::new((step - gap).max(1.0), strip.h),
        }
    }

    pub fn new(view: UiView, anchor_y: f32, actions: usize, detail_height: f32) -> Self {
        let btn_w = 104.0;
        let btn_h = 84.0;
        let btn_step = 110.0;
        let strip_h = btn_h;
        let height = detail_height.clamp(36.0, (view.height - strip_h - 40.0).max(36.0));
        let menu_y = anchor_y.min(view.height - strip_h).max(height + 20.0);
        let content_width = actions.max(1) as f32 * btn_step - (btn_step - btn_w) + 2.0;
        Self {
            detail: Rect::new(6.0, menu_y - height, 364.0, height),
            strip: Rect::new(0.0, menu_y, content_width.min(view.width - 2.0), strip_h),
            content_width,
            glossy_buttons: true,
            single_click: false,
            button_step: btn_step,
            button_size: Vec2::new(btn_w, btn_h),
        }
    }

    pub fn item_detail_width(view: UiView) -> f32 {
        440.0_f32.min((view.width - 12.0).max(120.0))
    }

    pub fn compact_item_detail_width(view: UiView) -> f32 {
        276.0_f32.min((view.width - 16.0).max(120.0))
    }

    pub fn desktop_item_detail_width(view: UiView) -> f32 {
        368.0_f32.min((view.width - 16.0).max(120.0))
    }

    /// Compact anchored item detail popup for Mobile: sleek card width (276px)
    /// and 2x-tall NRO glossy action buttons (88x74) for comfortable tapping.
    pub fn anchored_compact(
        view: UiView,
        anchor: Rect,
        actions: usize,
        detail_height: f32,
    ) -> Self {
        Self::anchored_glossy(
            view,
            anchor,
            actions,
            detail_height,
            Self::compact_item_detail_width(view),
            88.0,
            74.0,
            94.0,
        )
    }

    /// Desktop anchored item detail popup for PC Unified Menu: readable card (368px)
    /// and 2x-tall NRO glossy action buttons (112x84).
    pub fn anchored_desktop(
        view: UiView,
        anchor: Rect,
        actions: usize,
        detail_height: f32,
    ) -> Self {
        Self::anchored_glossy(
            view,
            anchor,
            actions,
            detail_height,
            Self::desktop_item_detail_width(view),
            112.0,
            84.0,
            118.0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn anchored_glossy(
        view: UiView,
        anchor: Rect,
        actions: usize,
        detail_height: f32,
        detail_w: f32,
        btn_w: f32,
        btn_h: f32,
        btn_step: f32,
    ) -> Self {
        let margin = 6.0;
        let gap = 4.0;
        let strip_gap = 4.0;
        let content_width = actions.max(1) as f32 * btn_step - (btn_step - btn_w) + 2.0;
        let strip_w = content_width.min((view.width - margin * 2.0).max(120.0));
        let popup_w = detail_w.max(strip_w);
        let popup_x = (anchor.center().x - popup_w * 0.5)
            .clamp(margin, (view.width - popup_w - margin).max(margin));
        let detail_x = popup_x + (popup_w - detail_w) * 0.5;
        let strip_x = popup_x + (popup_w - strip_w) * 0.5;

        let max_detail_h = (view.height - btn_h - strip_gap - margin * 2.0).max(36.0);
        let detail_h = detail_height.clamp(36.0, max_detail_h);
        let total_height = detail_h + strip_gap + btn_h;
        let last_top = (view.height - margin - total_height).max(margin);
        let below = anchor.bottom() + gap;
        let above = anchor.y - gap - total_height;
        let detail_y = if below <= last_top {
            below.max(margin)
        } else if above >= margin {
            above.min(last_top)
        } else {
            below.clamp(margin, last_top)
        };
        let strip_y = detail_y + detail_h + strip_gap;

        Self {
            detail: Rect::new(detail_x, detail_y, detail_w, detail_h),
            strip: Rect::new(strip_x, strip_y, strip_w, btn_h),
            content_width,
            glossy_buttons: true,
            single_click: false,
            button_step: btn_step,
            button_size: Vec2::new(btn_w, btn_h),
        }
    }

    /// Opens below or above the selected item when there is room. Tall lists use the
    /// available viewport height and can overlap the selected item.
    pub fn anchored(view: UiView, anchor: Rect, actions: usize, detail_height: f32) -> Self {
        Self::anchored_glossy(
            view,
            anchor,
            actions,
            detail_height,
            Self::item_detail_width(view),
            104.0,
            84.0,
            110.0,
        )
    }

    pub fn bottom(view: UiView, actions: usize) -> Self {
        let btn_w = 104.0;
        let btn_h = 84.0;
        let btn_step = 110.0;
        let content_width = actions.max(1) as f32 * btn_step - (btn_step - btn_w) + 2.0;
        Self {
            detail: Rect::default(),
            strip: Rect::new(
                ((view.width - content_width) * 0.5).max(0.0),
                view.height - btn_h,
                content_width.min(view.width - 2.0),
                btn_h,
            ),
            content_width,
            glossy_buttons: true,
            single_click: false,
            button_step: btn_step,
            button_size: Vec2::new(btn_w, btn_h),
        }
    }

    pub fn confirmation(view: UiView, text_height: f32) -> Self {
        let padding = if view.width > 640.0 { 160.0 } else { 70.0 };
        let height = (text_height + 76.0).clamp(160.0, (view.height - 100.0).max(160.0));
        Self {
            detail: Rect::new(
                padding,
                view.height - height - 76.0,
                view.width - padding * 2.0,
                height,
            ),
            strip: Rect::new(view.width * 0.5 - 148.0, view.height - 100.0, 296.0, 48.0),
            content_width: 296.0,
            glossy_buttons: true,
            single_click: true,
            button_step: 156.0,
            button_size: Vec2::new(136.0, 48.0),
        }
    }

    pub fn button(self, index: usize, offset: f32) -> Rect {
        Rect::new(
            self.strip.x + 2.0 + index as f32 * self.button_step - offset,
            self.strip.y,
            self.button_size.x,
            self.button_size.y,
        )
    }

    fn contains(self, point: Vec2) -> bool {
        self.detail.contains(point) || self.strip.contains(point)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ContextMenuEvent {
    Action(usize),
    Dismiss,
}

#[derive(Default)]
pub(super) struct ContextMenuState {
    pub anchor_y: f32,
    pub anchor_rect: Option<Rect>,
    pub buttons: ScrollState,
    pub opened_at: Option<crate::clock::Instant>,
    keyboard_selection: Option<usize>,
    pointer_choice: Option<usize>,
    just_opened: bool,
    outside: OutsideClick,
}

impl ContextMenuState {
    pub fn open(&mut self, anchor_y: f32) {
        *self = Self {
            anchor_y,
            anchor_rect: None,
            opened_at: Some(crate::clock::Instant::now()),
            just_opened: true,
            ..Self::default()
        };
    }

    pub fn open_rect(&mut self, anchor: Rect) {
        *self = Self {
            anchor_y: anchor.bottom(),
            anchor_rect: Some(anchor),
            opened_at: Some(crate::clock::Instant::now()),
            just_opened: true,
            ..Self::default()
        };
    }

    pub fn open_progress(&self) -> f32 {
        self.opened_at.map_or(1.0, |at| {
            (at.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0)
        })
    }

    pub fn is_ready_for_click(&self) -> bool {
        self.opened_at
            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_millis(300))
    }

    pub fn selected_action(&self) -> Option<usize> {
        // The original PC menu starts on the first command. Touch starts unfocused.
        self.keyboard_selection
            .or((!cfg!(any(target_os = "android", target_os = "ios"))).then_some(0))
    }

    pub fn update_keyboard(
        &mut self,
        layout: ContextMenuLayout,
        actions: usize,
        direction: i8,
        confirm: bool,
    ) -> Option<ContextMenuEvent> {
        if self.just_opened || actions == 0 {
            return None;
        }
        let mut selected = self
            .selected_action()
            .filter(|&index| index < actions)
            .unwrap_or(0);
        if direction != 0 {
            selected = if direction > 0 {
                (selected + 1) % actions
            } else {
                selected.checked_sub(1).unwrap_or(actions - 1)
            };
            self.keyboard_selection = Some(selected);
            self.pointer_choice = Some(selected);
            let button = layout.button(selected, self.buttons.offset);
            let offset = self.buttons.offset + (button.right() - layout.strip.right()).max(0.0)
                - (layout.strip.x - button.x).max(0.0);
            self.buttons
                .set_offset(offset.clamp(0.0, (layout.content_width - layout.strip.w).max(0.0)));
        }
        confirm.then_some(ContextMenuEvent::Action(selected))
    }

    pub fn update(
        &mut self,
        layout: ContextMenuLayout,
        input: ScrollInput,
    ) -> Option<ContextMenuEvent> {
        if self.just_opened {
            self.just_opened = false;
            return None;
        }
        let dismiss = self.outside.update(layout.contains(input.pointer), input);
        let click = self
            .buttons
            .update(layout.strip, layout.content_width, true, input);
        if dismiss {
            return Some(ContextMenuEvent::Dismiss);
        }
        click.and_then(|point| {
            let index =
                ((point.x - layout.strip.x + self.buttons.offset) / layout.button_step) as usize;
            if !layout.button(index, self.buttons.offset).contains(point) {
                return None;
            }
            self.keyboard_selection = Some(index);
            self.pointer_choice = Some(index);
            Some(ContextMenuEvent::Action(index))
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct NpcMenuLayout {
    pub strip: Rect,
    pub speech: Rect,
    pub button_size: f32,
    pub gap: f32,
    pub content_width: f32,
    pub unit: f32,
}

impl NpcMenuLayout {
    pub fn new(view: UiView, count: usize, speech_height: f32) -> Self {
        Self::with_button_size(view, count, speech_height, 116.0)
    }

    pub fn compact(view: UiView, count: usize, speech_height: f32) -> Self {
        Self::with_button_size(view, count, speech_height, 116.0)
    }

    fn with_button_size(view: UiView, count: usize, speech_height: f32, size: f32) -> Self {
        let unit = (view.height / 600.0)
            .clamp(0.75, 2.0)
            .min(view.width / 640.0);
        let button_size = size * unit;
        let gap = 8.0 * unit;
        let content_width = if count > 0 {
            (count - 1) as f32 * (button_size + gap) + button_size
        } else {
            0.0
        };
        let width = content_width.max(button_size).min(view.width - 60.0 * unit);
        let strip = Rect::new(
            (view.width - width) * 0.5,
            view.height - button_size - 8.0 * unit,
            width,
            button_size,
        );
        let speech_width = (view.width - 100.0 * unit).min(width.max(700.0 * unit));
        let speech_height = speech_height.clamp(64.0 * unit, view.height * 0.34);
        Self {
            strip,
            speech: Rect::new(
                (view.width - speech_width) * 0.5,
                strip.y - speech_height - 7.0 * unit,
                speech_width,
                speech_height,
            ),
            button_size,
            gap,
            content_width,
            unit,
        }
    }

    pub fn button(self, index: usize, offset: f32) -> Rect {
        Rect::new(
            self.strip.x + index as f32 * (self.button_size + self.gap) - offset,
            self.strip.y,
            self.button_size,
            self.button_size,
        )
    }

    pub fn reveal(self, index: usize, offset: f32) -> f32 {
        let left = index as f32 * (self.button_size + self.gap);
        let offset = if left < offset {
            left
        } else if left + self.button_size > offset + self.strip.w {
            left + self.button_size - self.strip.w
        } else {
            offset
        };
        offset.clamp(0.0, (self.content_width - self.strip.w).max(0.0))
    }
}

pub(super) fn select_or_activate<T: Copy + PartialEq>(selected: &mut Option<T>, choice: T) -> bool {
    selected.replace(choice) == Some(choice)
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct OutsideClick {
    press: Option<Vec2>,
    dragged: bool,
    ignore_release: bool,
}

impl OutsideClick {
    pub fn suppress_current_press(&mut self) {
        self.press = None;
        self.dragged = false;
        self.ignore_release = true;
    }

    pub fn update(&mut self, inside: bool, input: ScrollInput) -> bool {
        if self.ignore_release {
            if input.released || (!input.down && !input.pressed) {
                self.ignore_release = false;
            }
            self.press = None;
            self.dragged = false;
            return false;
        }
        if input.pressed {
            self.press = (!inside).then_some(input.pointer);
            self.dragged = false;
        }
        if let Some(start) = self.press {
            self.dragged |= start.distance(input.pointer) > 6.0;
        }
        let dismiss = input.released && self.press.is_some() && !self.dragged && !inside;
        if input.released || (!input.down && !input.pressed) {
            self.press = None;
        }
        dismiss
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ScrollState {
    pub offset: f32,
    target: f32,
    press: Option<(Vec2, f32)>,
    dragged: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ScrollInput {
    pub pointer: Vec2,
    pub pressed: bool,
    pub down: bool,
    pub released: bool,
    pub wheel: f32,
    pub dt: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TapPointer {
    Mouse,
    Touch(u64),
}

#[derive(Default)]
pub(super) struct TabTap {
    press: Option<(TapPointer, Vec2)>,
    completed: Cell<Option<(Vec2, Vec2)>>,
}

impl TabTap {
    pub fn start_frame(&self) {
        self.completed.set(None);
    }

    pub fn update(&mut self, pointer: TapPointer, phase: TouchPhase, position: Vec2) {
        match phase {
            TouchPhase::Started => self.press = Some((pointer, position)),
            TouchPhase::Cancelled => self.press = None,
            _ => {
                let Some((owner, start)) = self.press else {
                    return;
                };
                if owner != pointer || start.distance_squared(position) > 36.0 {
                    self.press = None;
                } else if phase == TouchPhase::Ended {
                    self.press = None;
                    self.completed.set(Some((start, position)));
                }
            }
        }
    }

    pub fn take_in(&self, rect: Rect) -> bool {
        if self.completed.get().is_some_and(|(start, end)| {
            rect.contains(start) && rect.contains(end)
        }) {
            self.completed.set(None);
            return true;
        }
        false
    }
}

impl ScrollState {
    /// Scrolls just far enough to show the focused row.
    pub fn reveal(&mut self, top: f32, height: f32, viewport: f32, length: f32) {
        let offset = self.offset.clamp(top + height.min(viewport) - viewport, top);
        self.set_offset(offset.clamp(0.0, (length - viewport).max(0.0)));
    }

    pub fn set_offset(&mut self, offset: f32) {
        *self = Self {
            offset,
            target: offset,
            ..Self::default()
        };
    }

    pub fn is_dragging(&self) -> bool {
        self.press.is_some() && self.dragged
    }

    pub fn update(
        &mut self,
        rect: Rect,
        length: f32,
        horizontal: bool,
        input: ScrollInput,
    ) -> Option<Vec2> {
        let extent = if horizontal { rect.w } else { rect.h };
        let limit = (length - extent).max(0.0);
        let hovered = rect.contains(input.pointer);
        self.offset = self.offset.clamp(0.0, limit);
        self.target = self.target.clamp(0.0, limit);
        if input.pressed && hovered {
            self.press = Some((input.pointer, self.offset));
            self.dragged = (self.target - self.offset).abs() > 0.5;
            self.target = self.offset;
        }
        if let Some((start, offset)) = self.press {
            let delta = if horizontal {
                input.pointer.x - start.x
            } else {
                input.pointer.y - start.y
            };
            if (input.down || input.released) && input.pointer.distance(start) > 6.0 {
                self.dragged = true;
            }
            if input.down && self.dragged {
                self.offset = (offset - delta).clamp(0.0, limit);
                self.target = self.offset;
            }
        }
        if hovered && input.wheel.is_finite() {
            self.target = (self.target - input.wheel * 36.0).clamp(0.0, limit);
            if input.wheel != 0.0 && self.press.is_some() {
                self.dragged = true;
            }
        }
        if input.dt.is_finite() && input.dt > 0.0 {
            self.offset += (self.target - self.offset) * (1.0 - (-16.0 * input.dt).exp());
        }
        if (self.target - self.offset).abs() < 0.05 {
            self.offset = self.target;
        }
        let clicked = input.released && self.press.is_some() && !self.dragged && hovered;
        if input.released || (!input.down && !input.pressed) {
            self.press = None;
        }
        clicked.then_some(input.pointer)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ItemContainer {
    Bag,
    Equipment,
    Box,
}

pub(super) const INVENTORY_PAGE_SIZE: usize = 20;

pub(super) fn inventory_pages(body: usize, bag: usize) -> usize {
    (body + bag).div_ceil(INVENTORY_PAGE_SIZE).max(1)
}

pub(super) fn inventory_slot(
    page: usize,
    row: usize,
    body: usize,
    bag: usize,
) -> Option<(ItemContainer, usize)> {
    if row >= INVENTORY_PAGE_SIZE {
        return None;
    }
    let index = page.checked_mul(INVENTORY_PAGE_SIZE)?.checked_add(row)?;
    if index < body {
        Some((ItemContainer::Equipment, index))
    } else if index - body < bag {
        Some((ItemContainer::Bag, index - body))
    } else {
        None
    }
}

#[allow(dead_code)]
pub(super) fn upgrade_background(level: u16) -> Option<u32> {
    match level {
        0..=8 => None,
        9 => Some(1_269_146),
        10 => Some(2_786_816),
        11 => Some(13_279_744),
        12 => Some(12_537_346),
        13 => Some(7_078_041),
        _ => Some(11_599_872),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct ItemSelection {
    pub container: ItemContainer,
    pub slot: usize,
    pub template_id: i16,
}

impl ItemSelection {
    pub fn matches(self, item: Option<&ItemEntry>) -> bool {
        item.is_some_and(|item| item.template_id == self.template_id && item.quantity > 0)
    }


}

pub(super) fn npc_choice(npc_id: i16, index: usize) -> Option<nro_protocol::Message> {
    Some(protocol::build_confirm_npc(
        npc_id,
        i8::try_from(index).ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_footer_balances_can_reduce_fractional_digits_without_changing_values() {
        assert_eq!(native_money_at_precision(107_770_000, 2), "107,77m");
        assert_eq!(native_money_at_precision(107_770_000, 1), "107,7m");
        assert_eq!(native_money_at_precision(107_770_000, 0), "107m");
        assert_eq!(native_money_at_precision(-107_770_000, 1), "-107,7m");
        assert_eq!(native_money_at_precision(13, 0), "13");
    }

    #[test]
    fn outside_clicks_require_a_full_click_outside_the_current_overlay() {
        for rect in [
            SidebarLayout::new(UiView::new(1024.0, 600.0)).bounds,
            UiView::new(1024.0, 600.0).panel(),
            NpcMenuLayout::new(UiView::new(1024.0, 600.0), 6, 64.0).speech,
        ] {
            let mut outside = OutsideClick::default();
            let point = vec2(rect.right() + 20.0, rect.center().y);
            assert!(!outside.update(
                false,
                ScrollInput {
                    pointer: point,
                    released: true,
                    ..Default::default()
                }
            ));
            assert!(!outside.update(
                false,
                ScrollInput {
                    pointer: point,
                    pressed: true,
                    down: true,
                    ..Default::default()
                }
            ));
            assert!(outside.update(
                false,
                ScrollInput {
                    pointer: point,
                    released: true,
                    ..Default::default()
                }
            ));
            outside.update(
                true,
                ScrollInput {
                    pointer: rect.center(),
                    pressed: true,
                    down: true,
                    ..Default::default()
                },
            );
            assert!(!outside.update(
                false,
                ScrollInput {
                    pointer: point,
                    released: true,
                    ..Default::default()
                }
            ));
        }
    }

    #[test]
    fn dragging_outside_and_returning_to_the_start_does_not_dismiss_the_menu() {
        let mut outside = OutsideClick::default();
        let start = vec2(700.0, 300.0);
        outside.update(
            false,
            ScrollInput {
                pointer: start,
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        outside.update(
            false,
            ScrollInput {
                pointer: start + vec2(20.0, 0.0),
                down: true,
                ..Default::default()
            },
        );
        assert!(!outside.update(
            false,
            ScrollInput {
                pointer: start,
                released: true,
                ..Default::default()
            }
        ));
    }

    #[test]
    fn outside_click_suppresses_opening_hud_press_and_release() {
        let mut outside = OutsideClick::default();
        let hud_btn = vec2(20.0, 140.0);
        // Frame 0: HUD button clicked on MouseDown -> panel opens & suppresses current press
        outside.suppress_current_press();
        assert!(!outside.update(
            false,
            ScrollInput {
                pointer: hud_btn,
                pressed: true,
                down: true,
                ..Default::default()
            }
        ));
        // Frame 1: Still holding mouse
        assert!(!outside.update(
            false,
            ScrollInput {
                pointer: hud_btn,
                down: true,
                ..Default::default()
            }
        ));
        // Frame 2: Releasing the HUD click must NOT close the newly opened menu!
        assert!(!outside.update(
            false,
            ScrollInput {
                pointer: hud_btn,
                released: true,
                ..Default::default()
            }
        ));
        // Later: an intentional fresh click outside closes cleanly
        assert!(!outside.update(
            false,
            ScrollInput {
                pointer: hud_btn,
                pressed: true,
                down: true,
                ..Default::default()
            }
        ));
        assert!(outside.update(
            false,
            ScrollInput {
                pointer: hud_btn,
                released: true,
                ..Default::default()
            }
        ));
    }

    #[test]
    fn mouse_wheel_eases_to_the_same_position_at_every_render_rate() {
        let rect = Rect::new(0.0, 0.0, 350.0, 400.0);
        for fps in [15, 30, 60, 144, 500, 2000] {
            let mut scroll = ScrollState::default();
            scroll.update(
                rect,
                2000.0,
                false,
                ScrollInput {
                    pointer: rect.center(),
                    wheel: -3.0,
                    ..Default::default()
                },
            );
            assert_eq!(scroll.offset, 0.0);
            for frame in 0..fps {
                let previous = scroll.offset;
                scroll.update(
                    rect,
                    2000.0,
                    false,
                    ScrollInput {
                        dt: 1.0 / fps as f32,
                        ..Default::default()
                    },
                );
                assert!(scroll.offset >= previous && scroll.offset <= 108.0);
                if frame == 0 {
                    assert!(scroll.offset > 0.0 && scroll.offset < 108.0);
                }
            }
            assert_eq!(scroll.offset, 108.0, "fps={fps}");
        }
    }

    #[test]
    fn wheel_animation_can_be_stopped_without_activating_a_moving_row() {
        let rect = Rect::new(0.0, 0.0, 350.0, 400.0);
        let mut scroll = ScrollState::default();
        scroll.update(
            rect,
            2000.0,
            false,
            ScrollInput {
                pointer: rect.center(),
                wheel: -3.0,
                dt: 1.0 / 60.0,
                ..Default::default()
            },
        );
        let stopped = scroll.offset;
        scroll.update(
            rect,
            2000.0,
            false,
            ScrollInput {
                pointer: rect.center(),
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        assert!(
            scroll
                .update(
                    rect,
                    2000.0,
                    false,
                    ScrollInput {
                        pointer: rect.center(),
                        released: true,
                        dt: 1.0 / 60.0,
                        ..Default::default()
                    }
                )
                .is_none()
        );
        assert_eq!(scroll.offset, stopped);
        scroll.update(
            rect,
            2000.0,
            false,
            ScrollInput {
                pointer: rect.center(),
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        assert!(
            scroll
                .update(
                    rect,
                    2000.0,
                    false,
                    ScrollInput {
                        pointer: rect.center(),
                        released: true,
                        ..Default::default()
                    }
                )
                .is_some()
        );
    }

    #[test]
    fn programmatic_scrolling_stays_put_and_wheel_outside_does_not_move_the_list() {
        let rect = Rect::new(0.0, 0.0, 350.0, 400.0);
        let mut scroll = ScrollState::default();
        scroll.set_offset(500.0);
        scroll.update(
            rect,
            2000.0,
            false,
            ScrollInput {
                pointer: vec2(700.0, 400.0),
                wheel: -20.0,
                dt: 1.0,
                ..Default::default()
            },
        );
        assert_eq!(scroll.offset, 500.0);
        scroll.update(
            rect,
            200.0,
            false,
            ScrollInput {
                dt: 1.0,
                ..Default::default()
            },
        );
        assert_eq!(scroll.offset, 0.0);
    }
    use macroquad::prelude::vec2;

    #[test]
    fn header_and_money_formatting_match_csharp_without_float_rounding() {
        for (value, expected) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1k"),
            (1_009, "1k"),
            (1_010, "1,01k"),
            (1_100, "1,1k"),
            (999_999, "999,99k"),
            (818_380_000, "818,38m"),
            (2_000_000_000_000, "2000b"),
            (-1_234, "-1,23k"),
        ] {
            assert_eq!(native_money(value), expected);
        }
        for (value, expected) in [
            (818_380_000, "818.380.000"),
            (99_999_999_999, "99.999.999.999"),
            (100_000_000_000, "100 Tỉ"),
            (100_010_000_000, "100,01 Tỉ"),
            (100_019_999_999, "100,01 Tỉ"),
            (2_000_000_000_000, "2.000 Tỉ"),
            (-100_100_000_000, "-100,1 Tỉ"),
        ] {
            assert_eq!(native_stat(value), expected);
        }
    }

    #[test]
    fn sidebar_geometry_matches_compact_csharp_reference_at_two_x() {
        let layout = SidebarLayout::new(UiView::new(1024.0, 600.0));
        assert_eq!(layout.bounds.w, 175.0 * 2.0);
        assert_eq!(layout.header.h, 50.0 * 2.0);
        for (index, tab) in layout.tabs.into_iter().enumerate() {
            assert_eq!(tab.x, (2.5 + index as f32 * 34.0) * 2.0);
            assert_eq!(tab.y, 52.0 * 2.0);
            assert_eq!(tab.w, 33.0 * 2.0);
            assert_eq!(tab.h, 20.0 * 2.0);
        }
        assert_eq!(layout.content.y, 75.0 * 2.0);
        assert_eq!(layout.content.w, 171.0 * 2.0);
        assert_eq!(layout.content.h, 600.0 - 91.0 * 2.0);
        assert_eq!(layout.footer.y, 600.0 - 15.0 * 2.0);
        assert_eq!(layout.footer.w, 173.0 * 2.0);
        assert_eq!(layout.close.x, 155.0 * 2.0);
    }

    #[test]
    fn inventory_pages_keep_body_before_bag_and_every_real_protocol_slot() {
        for (body, bag) in [(0, 0), (6, 14), (13, 30), (13, 60), (13, 255), (24, 30)] {
            let mut actual = Vec::new();
            for page in 0..inventory_pages(body, bag) {
                for row in 0..INVENTORY_PAGE_SIZE {
                    if let Some(slot) = inventory_slot(page, row, body, bag) {
                        actual.push(slot);
                    }
                }
            }
            let expected: Vec<_> = (0..body)
                .map(|slot| (ItemContainer::Equipment, slot))
                .chain((0..bag).map(|slot| (ItemContainer::Bag, slot)))
                .collect();
            assert_eq!(actual, expected);
            assert_eq!(inventory_slot(usize::MAX, 1, body, bag), None);
        }
        assert_eq!(upgrade_background(8), None);
        assert_eq!(upgrade_background(9), Some(1269146));
        assert_eq!(upgrade_background(13), Some(7078041));
        assert_eq!(upgrade_background(14), Some(11599872));
    }

    #[test]
    fn layouts_and_all_five_tabs_fit_viewports_and_zoom_preferences() {
        for size in [
            vec2(640.0, 360.0),
            vec2(1024.0, 600.0),
            vec2(1920.0, 1080.0),
            vec2(360.0, 640.0),
        ] {
            for preference in [0.75, 1.0, 1.5, 2.0] {
                let view = UiView::with_scale(size.x, size.y, preference);
                let sidebar = SidebarLayout::new(view);
                assert_eq!(sidebar.bounds.w, 350.0);
                assert!(sidebar.bounds.right() < view.width);
                for rect in sidebar.tabs.into_iter().chain([
                    sidebar.header,
                    sidebar.content,
                    sidebar.footer,
                    sidebar.close,
                ]) {
                    assert!(rect.x >= sidebar.bounds.x && rect.right() <= sidebar.bounds.right());
                }
                for rect in sidebar.tabs.into_iter().chain([
                    sidebar.content,
                    sidebar.footer,
                    sidebar.close,
                    ContextMenuLayout::new(view, 300.0, 2, 1000.0).detail,
                ]) {
                    assert!(
                        rect.x >= 0.0 && rect.y >= 0.0 && rect.w > 0.0 && rect.h > 0.0,
                        "{rect:?}"
                    );
                    assert!(
                        rect.right() <= view.width && rect.bottom() <= view.height,
                        "{rect:?}"
                    );
                }
                for count in [0, 1, 6, 16, 255] {
                    let menu = NpcMenuLayout::new(view, count, 1000.0);
                    assert!(menu.speech.y >= 0.0);
                    assert!(menu.strip.right() <= view.width && menu.strip.bottom() <= view.height);
                    if count > 0 {
                        let offset = menu.reveal(count - 1, 0.0);
                        let last = menu.button(count - 1, offset);
                        assert!(last.right() <= menu.strip.right() + 0.02);
                        assert!(last.x >= menu.strip.x - 0.02);
                    }
                }
            }
        }
    }

    #[test]
    fn shortcut_chooser_uses_the_bottom_strip_and_scrolls_to_the_last_slot() {
        for view in [UiView::new(1024.0, 600.0), UiView::new(640.0, 360.0)] {
            let layout = ContextMenuLayout::bottom(view, 10);
            assert_eq!(layout.strip.bottom(), view.height);
            assert_eq!(layout.detail, Rect::default());
            let mut menu = ContextMenuState::default();
            menu.open(0.0);
            menu.update(layout, ScrollInput::default());
            menu.update(
                layout,
                ScrollInput {
                    pointer: layout.strip.center(),
                    wheel: -100.0,
                    dt: 1.0,
                    ..Default::default()
                },
            );
            let last = layout.button(9, menu.buttons.offset).center();
            assert!(layout.strip.contains(last));
            // 1-click activates slot 9 on release
            assert_eq!(
                menu.update(
                    layout,
                    ScrollInput {
                        pointer: last,
                        pressed: true,
                        down: true,
                        ..Default::default()
                    }
                ),
                None
            );
            assert_eq!(
                menu.update(
                    layout,
                    ScrollInput {
                        pointer: last,
                        released: true,
                        ..Default::default()
                    }
                ),
                Some(ContextMenuEvent::Action(9))
            );
        }
    }

    #[test]
    fn centered_bottom_menus_and_confirmations_use_local_button_coordinates() {
        let view = UiView::new(1024.0, 600.0);
        for layout in [
            ContextMenuLayout::bottom(view, 2),
            ContextMenuLayout::confirmation(view, 72.0),
        ] {
            assert!(layout.strip.x > 0.0);
            let mut menu = ContextMenuState::default();
            menu.open(0.0);
            menu.update(layout, ScrollInput::default());
            let cancel = layout.button(1, 0.0).center();
            assert_eq!(
                menu.update(
                    layout,
                    ScrollInput {
                        pointer: cancel,
                        pressed: true,
                        down: true,
                        ..Default::default()
                    }
                ),
                None
            );
            assert_eq!(
                menu.update(
                    layout,
                    ScrollInput {
                        pointer: cancel,
                        released: true,
                        ..Default::default()
                    }
                ),
                Some(ContextMenuEvent::Action(1))
            );
        }
    }

    #[test]
    fn a_release_over_another_action_is_not_a_click_even_without_an_intermediate_frame() {
        let layout = ContextMenuLayout::new(UiView::new(1024.0, 600.0), 360.0, 2, 144.0);
        let mut menu = ContextMenuState::default();
        menu.open(360.0);
        menu.update(layout, ScrollInput::default());
        menu.update(
            layout,
            ScrollInput {
                pointer: layout.button(0, 0.0).center(),
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: layout.button(1, 0.0).center(),
                    released: true,
                    ..Default::default()
                }
            ),
            None
        );
    }

    #[test]
    fn a_release_over_a_different_row_does_not_activate_the_list() {
        let area = Rect::new(0.0, 0.0, 340.0, 300.0);
        let mut scroll = ScrollState::default();
        scroll.update(
            area,
            900.0,
            false,
            ScrollInput {
                pointer: vec2(100.0, 30.0),
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        assert_eq!(
            scroll.update(
                area,
                900.0,
                false,
                ScrollInput {
                    pointer: vec2(100.0, 90.0),
                    released: true,
                    ..Default::default()
                }
            ),
            None
        );
    }

    #[test]
    fn context_menus_keep_csharp_pixel_sizes_and_follow_the_selected_row() {
        let view = UiView::new(1024.0, 600.0);
        let menu = ContextMenuLayout::new(view, 360.0, 2, 144.0);
        assert_eq!(menu.strip.x, 0.0);
        assert_eq!(menu.strip.y, 360.0);
        assert_eq!(menu.strip.w, 216.0);
        assert_eq!(menu.detail, Rect::new(6.0, 216.0, 364.0, 144.0));
        assert_eq!(menu.button(0, 0.0), Rect::new(2.0, 360.0, 104.0, 84.0));
        assert_eq!(menu.button(1, 0.0).x, 112.0);
        let top = ContextMenuLayout::new(view, 160.0, 1, 240.0);
        assert_eq!(top.detail.y, 20.0);
        assert_eq!(top.strip.y, 260.0);
        let bottom = ContextMenuLayout::new(view, 580.0, 2, 2000.0);
        assert_eq!(bottom.detail.h, 476.0);
        assert_eq!(bottom.strip.y, 516.0);
        assert_eq!(bottom.strip.bottom(), view.height);
    }

    #[test]
    fn keyboard_context_menu_ignores_opening_enter_and_reveals_wrapped_selection() {
        let layout = ContextMenuLayout::bottom(UiView::new(800.0, 480.0), 8);
        let mut menu = ContextMenuState::default();
        let initial_selection = (!cfg!(any(target_os = "android", target_os = "ios"))).then_some(0);
        menu.open(0.0);
        assert_eq!(menu.selected_action(), initial_selection);
        assert_eq!(menu.update_keyboard(layout, 8, 0, true), None);
        menu.update(layout, ScrollInput::default());

        assert_eq!(menu.update_keyboard(layout, 8, -1, false), None);
        assert_eq!(menu.keyboard_selection, Some(7));
        assert!(layout.button(7, menu.buttons.offset).right() <= layout.strip.right());
        assert_eq!(
            menu.update_keyboard(layout, 8, 0, true),
            Some(ContextMenuEvent::Action(7))
        );

        assert_eq!(menu.update_keyboard(layout, 8, 1, false), None);
        assert_eq!(menu.keyboard_selection, Some(0));
        assert!(layout.button(0, menu.buttons.offset).x >= layout.strip.x);
        menu.open_rect(Rect::new(55.0, 65.0, 40.0, 40.0));
        assert_eq!(menu.selected_action(), initial_selection);
    }

    #[test]
    fn context_menu_ignores_opening_release_and_dismisses_only_the_outside_click() {
        let layout = ContextMenuLayout::new(UiView::new(1024.0, 600.0), 360.0, 2, 144.0);
        let mut menu = ContextMenuState::default();
        menu.open(360.0);
        let outside = vec2(800.0, 220.0);
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: outside,
                    released: true,
                    ..Default::default()
                }
            ),
            None
        );
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: outside,
                    pressed: true,
                    down: true,
                    ..Default::default()
                }
            ),
            None
        );
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: outside,
                    released: true,
                    ..Default::default()
                }
            ),
            Some(ContextMenuEvent::Dismiss)
        );
    }

    #[test]
    fn context_menu_preserves_detail_interactions_and_actions_fire_on_release() {
        let layout = ContextMenuLayout::new(UiView::new(1024.0, 600.0), 360.0, 2, 144.0);
        let mut menu = ContextMenuState::default();
        menu.open(360.0);
        menu.update(layout, ScrollInput::default());
        let inside = layout.detail.center();
        menu.update(
            layout,
            ScrollInput {
                pointer: inside,
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: inside,
                    released: true,
                    ..Default::default()
                }
            ),
            None
        );
        let button = layout.button(1, 0.0).center();
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: button,
                    pressed: true,
                    down: true,
                    ..Default::default()
                }
            ),
            None
        );
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: button,
                    released: true,
                    ..Default::default()
                }
            ),
            Some(ContextMenuEvent::Action(1))
        );
        menu.update(
            layout,
            ScrollInput {
                pointer: button,
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        menu.update(
            layout,
            ScrollInput {
                pointer: button + vec2(40.0, 0.0),
                down: true,
                ..Default::default()
            },
        );
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: button + vec2(40.0, 0.0),
                    released: true,
                    ..Default::default()
                }
            ),
            None
        );
        menu.update(
            layout,
            ScrollInput {
                pointer: inside,
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: vec2(800.0, 500.0),
                    released: true,
                    ..Default::default()
                }
            ),
            None
        );
    }

    #[test]
    fn context_menu_scrolls_long_shortcut_choices_without_activating_them() {
        let layout = ContextMenuLayout::new(UiView::new(800.0, 480.0), 300.0, 8, 84.0);
        let mut menu = ContextMenuState::default();
        menu.open(300.0);
        menu.update(layout, ScrollInput::default());
        menu.update(
            layout,
            ScrollInput {
                pointer: layout.strip.center(),
                wheel: -100.0,
                dt: 1.0,
                ..Default::default()
            },
        );
        assert_eq!(menu.buttons.offset, layout.content_width - layout.strip.w);
        let last = layout.button(7, menu.buttons.offset).center();
        menu.update(
            layout,
            ScrollInput {
                pointer: last,
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        assert_eq!(
            menu.update(
                layout,
                ScrollInput {
                    pointer: last,
                    released: true,
                    ..Default::default()
                }
            ),
            Some(ContextMenuEvent::Action(7))
        );
    }

    #[test]
    fn scrolling_reaches_last_slot_and_dragging_does_not_activate_rows() {
        let rect = Rect::new(0.0, 0.0, 440.0, 300.0);
        let mut scroll = ScrollState::default();
        scroll.update(
            rect,
            255.0 * 50.0,
            false,
            ScrollInput {
                pointer: vec2(50.0, 100.0),
                wheel: -1000.0,
                dt: 1.0,
                ..Default::default()
            },
        );
        assert_eq!(scroll.offset, 255.0 * 50.0 - 300.0);
        scroll.update(
            rect,
            1000.0,
            false,
            ScrollInput {
                pointer: vec2(50.0, 100.0),
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        scroll.update(
            rect,
            1000.0,
            false,
            ScrollInput {
                pointer: vec2(50.0, 180.0),
                down: true,
                ..Default::default()
            },
        );
        assert_eq!(
            scroll.update(
                rect,
                1000.0,
                false,
                ScrollInput {
                    pointer: vec2(50.0, 180.0),
                    released: true,
                    ..Default::default()
                }
            ),
            None
        );
        scroll.update(
            rect,
            1000.0,
            false,
            ScrollInput {
                pointer: vec2(50.0, 100.0),
                pressed: true,
                down: true,
                ..Default::default()
            },
        );
        assert!(
            scroll
                .update(
                    rect,
                    1000.0,
                    false,
                    ScrollInput {
                        pointer: vec2(50.0, 100.0),
                        released: true,
                        ..Default::default()
                    }
                )
                .is_some()
        );
        scroll.update(rect, 10.0, false, ScrollInput::default());
        assert_eq!(scroll.offset, 0.0);
    }

    #[test]
    fn item_selection_requires_the_same_template_and_a_positive_quantity() {
        let selection = ItemSelection {
            container: ItemContainer::Bag,
            slot: 37,
            template_id: 12,
        };
        assert!(!selection.matches(None));
        let mut item = ItemEntry {
            template_id: 12,
            quantity: 1,
            ..Default::default()
        };
        assert!(selection.matches(Some(&item)));
        item.quantity = 0;
        assert!(!selection.matches(Some(&item)));
        item.quantity = 1;
        item.template_id = 13;
        assert!(!selection.matches(Some(&item)));
    }

    #[test]
    fn npc_choice_uses_the_selected_index_and_rejects_overflow() {
        assert_eq!(npc_choice(21, 37).unwrap().payload, vec![0, 21, 37]);
        assert!(npc_choice(21, 128).is_none());
    }

    #[test]
    fn anchored_context_menu_sits_below_selected_grid_cell_and_flips_at_bottom() {
        let view = UiView::new(1024.0, 600.0);

        // Slot #38 on the right-hand bag grid: popup must open directly below it (not on the far left!).
        let mid_cell = Rect::new(685.0, 260.0, 82.0, 46.0);
        let below = ContextMenuLayout::anchored(view, mid_cell, 3, 100.0);
        assert!(below.detail.y >= mid_cell.bottom());
        assert!(below.strip.y >= below.detail.bottom());
        assert!(below.detail.x > 400.0);
        assert!(below.detail.right() <= view.width - 5.5);
        assert!(below.strip.bottom() <= view.height - 5.5);
        assert!((below.detail.center().x - mid_cell.center().x).abs() <= 1.0);

        // Rightmost column cell clamps cleanly inside right margin.
        let right_cell = Rect::new(900.0, 210.0, 82.0, 46.0);
        let clamped = ContextMenuLayout::anchored(view, right_cell, 3, 100.0);
        assert!(clamped.detail.y >= right_cell.bottom());
        assert!(clamped.detail.right() <= view.width - 5.5);
        assert!(clamped.strip.right() <= view.width - 5.5);

        // Bottom-row cell has no room below, so popup flips cleanly above without overlapping the cell.
        let bottom_cell = Rect::new(685.0, 510.0, 82.0, 46.0);
        let above = ContextMenuLayout::anchored(view, bottom_cell, 3, 100.0);
        assert!(above.strip.bottom() <= bottom_cell.y);
        assert!(above.detail.bottom() <= above.strip.y);
        assert!(above.detail.y >= 6.0);
        assert!(above.detail.x > 400.0);
    }

    #[test]
    fn long_item_details_use_available_height_without_hiding_actions() {
        let view = UiView::new(800.0, 480.0);
        let cell = Rect::new(630.0, 220.0, 82.0, 46.0);
        let popup = ContextMenuLayout::anchored(view, cell, 3, 640.0);
        assert_eq!(popup.detail.h, 380.0);
        assert_eq!(popup.detail.w, 440.0);
        assert!(popup.detail.contains(cell.center()));
        assert!(popup.detail.right() <= view.width - 6.0);
        assert!(popup.detail.bottom() < popup.strip.y);
        assert_eq!(popup.strip.bottom(), view.height - 6.0);
    }

    #[test]
    fn compact_anchored_item_detail_uses_smaller_card_and_sleek_action_buttons() {
        for (w, h) in [(800.0, 480.0), (871.0, 490.0), (1089.0, 490.0)] {
            let view = UiView::new(w, h);
            let cell = Rect::new(w * 0.55, 220.0, 72.0, 46.0);
            let popup = ContextMenuLayout::anchored_compact(view, cell, 3, 140.0);
            assert!(popup.detail.w <= 276.0);
            assert_eq!(popup.strip.h, 74.0);
            assert!(popup.detail.x >= 6.0 && popup.detail.right() <= view.width - 5.5);
            assert!(popup.strip.x >= 6.0 && popup.strip.right() <= view.width - 5.5);
            assert!(popup.detail.bottom() < popup.strip.y);
            assert!(popup.strip.bottom() <= view.height - 5.5);
        }
    }

    #[test]
    fn desktop_anchored_item_detail_is_larger_than_mobile_compact() {
        let view = UiView::new(1024.0, 600.0);
        let cell = Rect::new(640.0, 240.0, 72.0, 46.0);
        let mobile = ContextMenuLayout::anchored_compact(view, cell, 2, 160.0);
        let desktop = ContextMenuLayout::anchored_desktop(view, cell, 2, 160.0);
        assert_eq!(mobile.detail.w, 276.0);
        assert_eq!(mobile.strip.h, 74.0);
        assert_eq!(desktop.detail.w, 368.0);
        assert_eq!(desktop.strip.h, 84.0);
        assert!(desktop.detail.w > mobile.detail.w);
        assert!(desktop.strip.h > mobile.strip.h);
        assert!(desktop.detail.right() <= view.width - 5.5);
        assert!(desktop.strip.bottom() <= view.height - 5.5);
    }
}
    #[test]
    fn tab_tap_requires_press_and_release_on_the_same_tab() {
        let left = Rect::new(0.0, 0.0, 50.0, 30.0);
        let right = Rect::new(50.0, 0.0, 50.0, 30.0);
        let mut tap = TabTap::default();
        let touch = TapPointer::Touch(1);

        tap.update(touch, TouchPhase::Started, Vec2::new(25.0, 85.0));
        tap.update(touch, TouchPhase::Ended, Vec2::new(25.0, 15.0));
        assert!(!tap.take_in(left));

        tap.update(touch, TouchPhase::Started, Vec2::new(49.0, 15.0));
        tap.update(touch, TouchPhase::Ended, Vec2::new(51.0, 15.0));
        assert!(!tap.take_in(left));
        assert!(!tap.take_in(right));
        tap.start_frame();

        tap.update(touch, TouchPhase::Started, Vec2::new(25.0, 15.0));
        tap.update(touch, TouchPhase::Moved, Vec2::new(25.0, 60.0));
        tap.update(touch, TouchPhase::Ended, Vec2::new(25.0, 15.0));
        assert!(!tap.take_in(left));

        tap.update(touch, TouchPhase::Started, Vec2::new(25.0, 15.0));
        tap.update(TapPointer::Touch(2), TouchPhase::Ended, Vec2::new(25.0, 15.0));
        assert!(!tap.take_in(left));

        tap.update(TapPointer::Mouse, TouchPhase::Started, Vec2::new(25.0, 15.0));
        tap.update(TapPointer::Mouse, TouchPhase::Ended, Vec2::new(28.0, 15.0));
        assert!(tap.take_in(left));
        assert!(!tap.take_in(left));
    }
