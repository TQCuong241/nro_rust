//! Bà Hạt Mít. Each Auto step uses the server's own menu and pays for at most
//! one more star. A stop prevents subsequent steps, never resubmits a packet.
use crate::{
    auto_items::{item_spl_stars, item_star_slots},
    clock::Instant,
    protocol::{build_combine, build_confirm_npc},
    state::{ActivePanel, GameState, ItemEntry, NpcDialog},
};
use nro_protocol::Message;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Drill,
    Insert,
}
impl Mode {
    pub fn from_tab(npc: i16, info: &str, title: &str) -> Option<Self> {
        if npc != 21 {
            return None;
        }
        if info.contains("có lỗ Sao Pha Lê") {
            Some(Self::Insert)
        } else if title.contains("trở thành trang bị pha lê") {
            Some(Self::Drill)
        } else {
            None
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Drill => "Đập sao pha lê",
            Self::Insert => "Ép sao pha lê",
        }
    }
    pub fn progress(self, item: &ItemEntry) -> u8 {
        match self {
            Self::Drill => item_star_slots(item),
            Self::Insert => item_spl_stars(item),
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Forge {
    pub mode: Option<Mode>,
    pub page: usize,
    pub material_tab: bool,
    pub phase: Phase,
    pub target: Option<u8>,
    pub selected_goal: Option<u8>,
    pub prompt_at: Option<Instant>,
    pub before: u8,
    pub request: Vec<(i8, i16)>,
    pub(crate) fingerprints: Vec<u64>,
    pub cancelling: bool,
    pub cost: String,
    pub started: Option<(i64, i64, i64, u8)>,
    pub status: String,
}
#[derive(Clone, Debug, Default)]
pub enum Phase {
    #[default]
    Ready,
    Preview {
        auto: bool,
        since: Instant,
    },
    Manual,
    OpenTargets(i8),
    TargetsPending(Instant),
    Targets(Vec<(u8, i8)>),
    Applying {
        since: Instant,
        stop: bool,
    },
    Next(Instant),
}
impl Forge {
    pub fn reset(&mut self, message: String) {
        self.status = message;
        self.phase = Phase::Ready;
        self.request.clear();
        self.fingerprints.clear();
        self.cancelling = false;
        self.target = None;
        self.selected_goal = None;
        self.prompt_at = None;
        self.started = None;
    }
    pub fn on_menu(&mut self, dialog: &NpcDialog) -> bool {
        if dialog.npc_id != 21 {
            return false;
        }
        let Some(mode) = self.mode else {
            return false;
        };
        match self.phase {
            Phase::Preview { auto, .. } => {
                let matches = match mode {
                    Mode::Drill => {
                        dialog.options.len() >= 4
                            && dialog.options[0].contains("x100")
                            && dialog.options[1].ends_with("x10 lần")
                            && dialog.options[2].starts_with("Nâng cấp")
                    }
                    Mode::Insert => dialog
                        .options
                        .first()
                        .is_some_and(|t| t.starts_with("Nạm sao")),
                };
                if !matches {
                    return false;
                }
                if self.cancelling {
                    self.reset("Đã dừng. Trang bị vẫn được chọn.".into());
                    return true;
                }
                let cost = match mode {
                    Mode::Drill => format!(
                        "{} · {}",
                        dialog.say.lines().skip(2).collect::<Vec<_>>().join(" · "),
                        dialog.options[2].lines().nth(1).unwrap_or("")
                    ),
                    Mode::Insert => dialog.say.lines().skip(2).collect::<Vec<_>>().join(" · "),
                };
                self.cost = cost;
                if !auto {
                    self.prompt_at = Some(Instant::now());
                    self.phase = Phase::Manual;
                    return true;
                }
                let Some(index) = dialog.options.iter().position(|s| {
                    s == match mode {
                        Mode::Drill => "Auto\nđập đồ",
                        Mode::Insert => "Auto ép\nsao pha lê",
                    }
                }) else {
                    self.reset("Máy chủ chưa hỗ trợ Auto ở bảng này.".into());
                    return true;
                };
                self.phase = Phase::OpenTargets(index as i8);
                true
            }
            Phase::TargetsPending(_) => {
                if !dialog.say.starts_with(match mode {
                    Mode::Drill => "Chọn số lỗ sao muốn đập",
                    Mode::Insert => "Chọn số sao muốn ép",
                }) {
                    return false;
                }
                if self.cancelling {
                    self.reset("Đã dừng. Trang bị vẫn được chọn.".into());
                    return true;
                }
                let targets = dialog
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| {
                        let star = s.strip_suffix(" sao")?.parse::<u8>().ok()?;
                        (star > 0 && star <= 12).then_some((star, i as i8))
                    })
                    .collect::<Vec<_>>();
                if targets.is_empty()
                    || targets[0].0 != self.before.saturating_add(1)
                    || targets.windows(2).any(|a| a[0].0 + 1 != a[1].0)
                {
                    self.reset("Mốc sao đã thay đổi. Hãy chọn lại món đồ.".into());
                } else {
                    self.selected_goal = Some(targets[0].0);
                    self.prompt_at = Some(Instant::now());
                    self.phase = Phase::Targets(targets);
                }
                true
            }
            _ => false,
        }
    }
}
pub fn item(state: &GameState, slot: i8) -> Option<&ItemEntry> {
    state
        .player
        .inventory
        .get(usize::try_from(slot).ok()?)?
        .as_ref()
        .filter(|i| i.quantity > 0)
}
pub fn suitable(state: &GameState, it: &ItemEntry, material: bool) -> bool {
    let Some(t) = state.item_templates.get(&it.template_id) else {
        return false;
    };
    if it.quantity <= 0 {
        return false;
    }
    if material {
        t.item_type == 30 || (14..=20).contains(&it.template_id)
    } else {
        matches!(t.item_type, 0..=5 | 32) && !it.options.iter().any(|o| o.option_id == 93)
    }
}
pub fn validate(state: &GameState) -> Result<u8, &'static str> {
    let mode = state.combine.forge.mode.ok_or("Hãy mở lại bảng pha lê.")?;
    let slots = &state.combine.selected_bag_slots;
    let equip = slots
        .first()
        .and_then(|&i| item(state, i))
        .filter(|it| suitable(state, it, false))
        .ok_or("Chọn trang bị trong hành trang.")?;
    if mode == Mode::Insert {
        let n = item_spl_stars(equip);
        if n >= item_star_slots(equip) {
            return Err("Hết lỗ trống. Hãy đập thêm lỗ trước khi ép.");
        }
        let gem = slots
            .get(1)
            .and_then(|&i| item(state, i))
            .filter(|it| suitable(state, it, true))
            .ok_or("Chọn Sao Pha Lê hoặc Ngọc Rồng.")?;
        let special = matches!(gem.template_id, 964 | 965 | 1416..=1422 | 1426..=1434 | 1842..=1848);
        if n >= 7 && !special {
            return Err("Từ ô thứ 8, hãy chọn Sao Pha Lê cấp 2, lấp lánh hoặc Ngọc Rồng VIP.");
        }
        if n < 7 && special {
            return Err("Viên này dùng cho ô thứ 8. Hãy chọn viên thường.");
        }
    }
    if slots.len() != if mode == Mode::Insert { 2 } else { 1 } {
        return Err("Hãy chọn lại nguyên liệu.");
    }
    Ok(mode.progress(equip))
}
fn selection(state: &GameState) -> Vec<(i8, i16)> {
    state
        .combine
        .selected_bag_slots
        .iter()
        .filter_map(|&i| Some((i, item(state, i)?.template_id)))
        .collect()
}
fn fingerprints(state: &GameState) -> Vec<u64> {
    state
        .combine
        .selected_bag_slots
        .iter()
        .filter_map(|&slot| Some(crate::auto_items::item_discard_fingerprint(item(state, slot)?).1))
        .collect()
}
pub fn preview(state: &mut GameState, auto: bool) -> Option<Message> {
    if !matches!(state.combine.forge.phase, Phase::Ready | Phase::Next(_)) || !can_run(state) {
        return None;
    }
    let n = match validate(state) {
        Ok(n) => n,
        Err(reason) => {
            state.combine.forge.reset(reason.to_string());
            return None;
        }
    };
    let slots = selection(state);
    state.combine.forge.fingerprints = fingerprints(state);
    let forge = &mut state.combine.forge;
    forge.request = slots;
    forge.before = n;
    forge.phase = Phase::Preview {
        auto,
        since: Instant::now(),
    };
    forge.status.clear();
    Some(build_combine(1, &state.combine.selected_bag_slots))
}
pub fn choose_goal(state: &mut GameState, star: u8) {
    let f = &mut state.combine.forge;
    let Phase::Targets(ref options) = f.phase else {
        return;
    };
    if f.target.is_none() && options.iter().any(|(n, _)| *n == star) {
        f.target = Some(star);
        f.started = Some((
            state.player.gold,
            state.player.gems,
            state.player.ruby,
            f.before,
        ));
    }
}
fn can_run(state: &GameState) -> bool {
    state.active_panel == ActivePanel::Combine
        && state.combine.npc_id == 21
        && state.map.map_id == 5
        && !state.map.is_loading
        && state.modal_notice.is_none()
        && state.mod_config.advanced.upgrade.is_none()
}
pub fn manual(state: &mut GameState, index: i8) -> Option<Message> {
    let f = &state.combine.forge;
    if !can_run(state)
        || !matches!(f.phase, Phase::Manual)
        || f.request != selection(state)
        || f.fingerprints != fingerprints(state)
        || validate(state) != Ok(f.before)
        || !matches!(
            (f.mode, index),
            (Some(Mode::Drill), 0..=2) | (Some(Mode::Insert), 0)
        )
    {
        return None;
    }
    state.combine.forge.phase = Phase::Applying {
        since: Instant::now(),
        stop: false,
    };
    Some(build_confirm_npc(21, index))
}
pub fn stop(state: &mut GameState) {
    let f = &mut state.combine.forge;
    if let Phase::Applying { ref mut stop, .. } = f.phase {
        *stop = true;
    } else if matches!(f.phase, Phase::Preview { .. } | Phase::TargetsPending(_)) {
        // Consume the reply for this menu without letting it replace the forge.
        f.cancelling = true;
    } else {
        f.reset("Đã dừng. Trang bị vẫn được chọn.".into());
    }
}
pub fn notice(state: &mut GameState, text: &str) {
    let f = &mut state.combine.forge;
    if f.mode.is_none()
        || state.active_panel != ActivePanel::Combine
        || !matches!(
            f.phase,
            Phase::Preview { .. } | Phase::TargetsPending(_) | Phase::Applying { .. }
        )
    {
        return;
    }
    let lower = text.to_lowercase();
    if [
        "trang bị",
        "pha lê",
        "nguyên liệu",
        "không đủ",
        "thiếu ngọc",
        "thiếu vàng",
        "bà hạt mít",
        "vật phẩm đã thay đổi",
        "lỗ sao",
        "ô sao",
    ]
    .iter()
    .any(|part| lower.contains(part))
    {
        f.reset(text.into());
    }
}
pub fn manual_result(state: &mut GameState, success: bool) {
    let f = &mut state.combine.forge;
    if f.mode.is_some() && matches!(f.phase, Phase::Applying { .. }) && f.target.is_none() {
        f.reset(
            if success {
                "Nâng cấp thành công!"
            } else {
                "Chưa thành công. Có thể thử lại trên món này."
            }
            .into(),
        );
    } else {
        state.combine.selected_bag_slots.clear();
    }
}
pub fn step(state: &mut GameState) -> Option<Message> {
    if !can_run(state) {
        return None;
    }
    let f = &state.combine.forge;
    if matches!(f.phase, Phase::Ready) {
        return None;
    }
    if let Phase::Applying { since, .. }
    | Phase::Preview { since, .. }
    | Phase::TargetsPending(since) = f.phase
    {
        if since.elapsed().as_secs() >= 10 {
            state
                .combine
                .forge
                .reset("Chưa nhận kết quả. Hãy kiểm tra hành trang trước khi thử lại.".into());
        }
        return None;
    }
    if f.request != selection(state)
        || f.fingerprints != fingerprints(state)
        || validate(state) != Ok(f.before)
    {
        state
            .combine
            .forge
            .reset("Trang bị hoặc nguyên liệu đã thay đổi. Auto đã dừng.".into());
        return None;
    }
    match &f.phase {
        Phase::OpenTargets(i) => {
            let choice = *i;
            state.combine.forge.phase = Phase::TargetsPending(Instant::now());
            Some(build_confirm_npc(21, choice))
        }
        Phase::Targets(options) if f.target.is_some() => {
            let Some(&(star, choice)) = options.first() else {
                return None;
            };
            if star != f.before.saturating_add(1)
                || star > f.target.unwrap()
                || options.last()?.0 < f.target.unwrap()
            {
                state
                    .combine
                    .forge
                    .reset("Mốc sao không còn phù hợp.".into());
                return None;
            }
            state.combine.forge.phase = Phase::Applying {
                since: Instant::now(),
                stop: false,
            };
            Some(build_confirm_npc(21, choice))
        }
        Phase::Next(since) if since.elapsed().as_millis() >= 650 => preview(state, true),
        _ => None,
    }
}
pub fn finish(state: &mut GameState, summary: &str, detail: &str) -> bool {
    let Some(mode) = state.combine.forge.mode else {
        return false;
    };
    if state.combine.npc_id != 21
        || state.map.map_id != 5
        || state.map.is_loading
        || state.mod_config.advanced.upgrade.is_some()
        || !matches!(
            state.active_panel,
            ActivePanel::Combine | ActivePanel::NpcMenu | ActivePanel::None
        )
        || state.npc_dialog.as_ref().is_some_and(|d| d.npc_id != 21)
    {
        return false;
    }
    let requested = state.combine.forge.request.clone();
    if requested.is_empty() || !matches!(state.combine.forge.phase, Phase::Applying { .. }) {
        return false;
    }
    state.combine.selected_bag_slots.retain(|&i| {
        let Some(it) = state
            .player
            .inventory
            .get(i as usize)
            .and_then(Option::as_ref)
        else {
            return false;
        };
        it.quantity > 0 && requested.contains(&(i, it.template_id))
    });
    let now = state
        .combine
        .selected_bag_slots
        .first()
        .and_then(|&i| item(state, i))
        .filter(|it| suitable(state, it, false))
        .map(|it| mode.progress(it));
    if now.is_none() {
        state.combine.selected_bag_slots.clear();
    }
    state.active_panel = ActivePanel::Combine;
    state.npc_dialog = None;
    let reason = validate(state).err();
    let refreshed = fingerprints(state);
    let material_changed =
        mode == Mode::Insert && refreshed.get(1) != state.combine.forge.fingerprints.get(1);
    let f = &mut state.combine.forge;
    f.material_tab = mode == Mode::Insert && state.combine.selected_bag_slots.len() < 2;
    let stopped = matches!(f.phase, Phase::Applying { stop: true, .. });
    let Some((star, goal, (gold, gems, ruby, start))) = now
        .zip(f.target)
        .zip(f.started)
        .map(|((a, b), c)| (a, b, c))
    else {
        f.reset(format!("{summary}  {detail}"));
        return true;
    };
    let progressed = star == f.before.saturating_add(1);
    let unit = if mode == Mode::Drill { "lỗ" } else { "sao" };
    let spent_gems = crate::state::format_number_vi(gems.saturating_sub(state.player.gems).max(0));
    let cost = match mode {
        Mode::Insert => format!(
            "{} viên · {spent_gems} ngọc · {} hồng ngọc",
            star.saturating_sub(start),
            crate::state::format_number_vi(ruby.saturating_sub(state.player.ruby).max(0))
        ),
        Mode::Drill => format!(
            "{} vàng · {spent_gems} ngọc",
            crate::state::format_number_vi(gold.saturating_sub(state.player.gold).max(0))
        ),
    };
    if star == start && !progressed {
        f.reset(if detail.is_empty() {
            summary.into()
        } else {
            format!("{summary} • {detail}")
        });
        return true;
    }
    let why = if !progressed {
        summary
    } else if star >= goal {
        "Đạt mốc"
    } else if stopped {
        "Đã dừng"
    } else if mode == Mode::Insert && state.combine.selected_bag_slots.len() < 2 {
        "Đã hết viên ở ô đã chọn"
    } else if material_changed {
        "Nguyên liệu đã thay đổi"
    } else if let Some(error) = reason {
        error
    } else {
        f.before = star;
        f.fingerprints = refreshed;
        f.status = format!("Đã đạt {star}/{goal} {unit} • {cost}");
        f.phase = Phase::Next(Instant::now());
        return true;
    };
    f.reset(format!(
        "{why} • Từ {start} lên {star}/{goal} {unit} • {cost}"
    ));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ItemOptionValue, ItemTemplate};
    use std::time::Duration;

    fn setup(mode: Mode) -> GameState {
        let mut s = GameState::new("offline".into(), 14445);
        s.map.map_id = 5;
        s.active_panel = ActivePanel::Combine;
        s.combine.npc_id = 21;
        s.combine.forge.mode = Some(mode);
        s.player.gems = 200;
        s.player.gold = 500_000_000;
        for (id, ty) in [
            (650, 0),
            (441, 30),
            (442, 30),
            (1416, 30),
            (1842, 30),
            (1843, 30),
            (1844, 30),
            (1845, 30),
            (1846, 30),
            (1847, 30),
            (1848, 30),
        ] {
            s.item_templates.insert(
                id,
                ItemTemplate {
                    id,
                    item_type: ty,
                    ..Default::default()
                },
            );
        }
        s.player.inventory = vec![
            Some(ItemEntry {
                template_id: 650,
                quantity: 1,
                options: vec![
                    ItemOptionValue {
                        option_id: 107,
                        param: 3,
                    },
                    ItemOptionValue {
                        option_id: 102,
                        param: 1,
                    },
                ],
                ..Default::default()
            }),
            Some(ItemEntry {
                template_id: 441,
                quantity: 2,
                slot: 1,
                ..Default::default()
            }),
        ];
        s.combine.selected_bag_slots = if mode == Mode::Insert {
            vec![0, 1]
        } else {
            vec![0]
        };
        s
    }
    fn quote(mode: Mode) -> NpcDialog {
        let (say, options) = match mode {
            Mode::Drill => (
                "Áo\n4 ô Sao Pha Lê\nTỉ lệ thành công: 20%\nCần 40000000 vàng",
                vec![
                    "Nâng cấp\n4 ngọc\nx100 lần",
                    "Nâng cấp\n4 ngọc\nx10 lần",
                    "Nâng cấp\n4 ngọc",
                    "Từ chối",
                    "Auto\nđập đồ",
                ],
            ),
            Mode::Insert => (
                "Áo\nÔ Sao Pha Lê thứ 2\n+5% hút HP\nSao pha lê đỏ (cần 10 ngọc)",
                vec!["Nạm sao\n10 ngọc", "Từ chối", "Auto ép\nsao pha lê"],
            ),
        };
        NpcDialog {
            npc_id: 21,
            say: say.into(),
            options: options.into_iter().map(String::from).collect(),
            ..Default::default()
        }
    }
    fn targets(s: &mut GameState) {
        let mode = s.combine.forge.mode.unwrap();
        assert!(s.combine.forge.on_menu(&quote(mode)));
        let index = if mode == Mode::Insert { 2 } else { 4 };
        assert_eq!(step(s).unwrap().payload, vec![0, 21, index]);
        assert!(step(s).is_none());
        let (say, max) = if mode == Mode::Insert {
            ("Chọn số sao muốn ép", 3)
        } else {
            ("Chọn số lỗ sao muốn đập", 8)
        };
        let options = (s.combine.forge.before + 1..=max)
            .map(|n| format!("{n} sao"))
            .chain(["Từ chối".to_owned()])
            .collect();
        assert!(s.combine.forge.on_menu(&NpcDialog {
            npc_id: 21,
            say: say.into(),
            options,
            ..Default::default()
        }));
    }
    fn start(s: &mut GameState, goal: u8) {
        assert_eq!(preview(s, true).unwrap().command, -81);
        targets(s);
        assert!(step(s).is_none());
        choose_goal(s, goal);
        assert_eq!(step(s).unwrap().payload, vec![0, 21, 0]);
        assert!(step(s).is_none());
    }
    fn advance(s: &mut GameState, id: usize) {
        s.player.inventory[0].as_mut().unwrap().options[id].param += 1;
        if id == 1 {
            s.player.gems -= 10;
            s.player.inventory[1].as_mut().unwrap().quantity -= 1;
        }
    }
    #[test]
    fn crystal_auto_insert_two_steps_and_restore_panel_after_last_material() {
        let mut s = setup(Mode::Insert);
        start(&mut s, 3);
        advance(&mut s, 1);
        assert!(finish(&mut s, "Đã ép 2/2 sao", ""));
        assert!(matches!(s.combine.forge.phase, Phase::Next(_)));
        assert!(step(&mut s).is_none());
        s.combine.forge.phase = Phase::Next(Instant::now() - Duration::from_secs(1));
        assert_eq!(step(&mut s).unwrap().payload, vec![1, 2, 0, 1]);
        targets(&mut s);
        assert_eq!(step(&mut s).unwrap().payload, vec![0, 21, 0]);
        advance(&mut s, 1);
        s.active_panel = ActivePanel::None;
        assert!(finish(&mut s, "Đã ép 3/3 sao", ""));
        assert_eq!(s.active_panel, ActivePanel::Combine);
        assert_eq!(s.combine.selected_bag_slots, [0]);
        assert!(s.combine.forge.status.contains("2 viên · 20 ngọc"));
        assert!(s.combine.forge.status.starts_with("Đạt mốc"));
        assert!(step(&mut s).is_none());
    }
    #[test]
    fn crystal_auto_drill_stops_after_sent_star_and_keeps_gear() {
        let mut s = setup(Mode::Drill);
        start(&mut s, 7);
        stop(&mut s);
        advance(&mut s, 0);
        assert!(finish(&mut s, "Đạt mốc", ""));
        assert!(s.combine.forge.status.starts_with("Đã dừng"));
        assert_eq!(s.combine.selected_bag_slots, [0]);
        assert!(step(&mut s).is_none());
        assert!(preview(&mut s, false).is_some());
    }
    #[test]
    fn crystal_auto_insufficient_funds_or_material_never_resubmits() {
        let mut s = setup(Mode::Drill);
        start(&mut s, 8);
        assert!(finish(&mut s, "Thiếu vàng", ""));
        assert!(s.combine.forge.status.contains("Thiếu vàng"));
        assert!(matches!(s.combine.forge.phase, Phase::Ready));
        assert!(step(&mut s).is_none());
        let mut s = setup(Mode::Insert);
        start(&mut s, 3);
        advance(&mut s, 1);
        s.player.inventory[1] = None;
        assert!(finish(&mut s, "Đạt mốc", ""));
        assert_eq!(s.combine.selected_bag_slots, [0]);
        assert!(s.combine.forge.status.starts_with("Đã hết viên"));
        assert!(step(&mut s).is_none());
    }
    #[test]
    fn crystal_auto_does_not_charge_unapproved_target_or_changed_selection() {
        let mut s = setup(Mode::Drill);
        preview(&mut s, true).unwrap();
        let mut unrelated = quote(Mode::Drill);
        unrelated.npc_id = 7;
        assert!(!s.combine.forge.on_menu(&unrelated));
        targets(&mut s);
        choose_goal(&mut s, 10);
        assert!(step(&mut s).is_none());
        choose_goal(&mut s, 5);
        s.player.inventory[0].as_mut().unwrap().options[1].param = 2;
        assert!(step(&mut s).is_none());
        assert!(matches!(s.combine.forge.phase, Phase::Ready));
        s.map.map_id = 6;
        assert!(preview(&mut s, true).is_none());
    }
    #[test]
    fn crystal_auto_timeout_or_cancel_consumes_no_more_packets() {
        let mut s = setup(Mode::Drill);
        preview(&mut s, true).unwrap();
        stop(&mut s);
        assert!(s.combine.forge.on_menu(&quote(Mode::Drill)));
        assert!(matches!(s.combine.forge.phase, Phase::Ready));
        assert!(step(&mut s).is_none());
        start(&mut s, 7);
        s.combine.forge.phase = Phase::Applying {
            since: Instant::now() - Duration::from_secs(12),
            stop: false,
        };
        assert!(step(&mut s).is_none());
        assert!(matches!(s.combine.forge.phase, Phase::Ready));
        assert!(s.combine.forge.status.starts_with("Chưa nhận"));
    }
    #[test]
    fn crystal_manual_preserves_selected_gear_even_on_failure() {
        for mode in [Mode::Insert, Mode::Drill] {
            let mut s = setup(mode);
            preview(&mut s, false).unwrap();
            assert!(s.combine.forge.on_menu(&quote(mode)));
            assert!(manual(&mut s, 4).is_none());
            let choice = if mode == Mode::Insert { 0 } else { 2 };
            assert_eq!(
                manual(&mut s, choice).unwrap().payload,
                vec![0, 21, choice as u8]
            );
            assert!(manual(&mut s, choice).is_none());
            manual_result(&mut s, mode == Mode::Insert);
            assert_eq!(s.combine.selected_bag_slots.first(), Some(&0));
            assert!(matches!(s.combine.forge.phase, Phase::Ready));
        }
    }
    #[test]
    fn crystal_insert_checks_slot_eight_and_full_equipment() {
        let mut s = setup(Mode::Insert);
        s.player.inventory[0].as_mut().unwrap().options[0].param = 8;
        s.player.inventory[0].as_mut().unwrap().options[1].param = 7;
        assert!(preview(&mut s, true).is_none());
        s.player.inventory[1].as_mut().unwrap().template_id = 1416;
        assert_eq!(validate(&s), Ok(7));
        // Ngọc Rồng 1–7 sao VIP (1842..=1848) are also valid for slot 8, and rejected on slots 1..=7.
        for vip_id in 1842..=1848 {
            s.player.inventory[1].as_mut().unwrap().template_id = vip_id;
            s.player.inventory[0].as_mut().unwrap().options[1].param = 7;
            assert_eq!(validate(&s), Ok(7), "vip dragon ball {vip_id} should fit slot 8");
            s.player.inventory[0].as_mut().unwrap().options[1].param = 6;
            assert!(validate(&s).is_err(), "vip dragon ball {vip_id} should reject slot 7");
        }
        s.player.inventory[0].as_mut().unwrap().options[1].param = 8;
        assert!(validate(&s).is_err());
    }
}
