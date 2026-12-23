use crate::{Gender, ItemOption, ItemTemplateId};

/// Ngọc Rồng 1–7 sao VIP (dùng nạm vào ô Sao Pha Lê thứ 8).
pub const VIP_DRAGON_BALL_FIRST_ID: i16 = 1842;
pub const VIP_DRAGON_BALL_LAST_ID: i16 = 1848;

/// Capsule mở ra 1 món trang bị Thần Linh có Set Kích Hoạt tự chọn (hành tinh, món, set).
pub const DIVINE_SKH_CHOICE_CAPSULE_ID: ItemTemplateId = ItemTemplateId(1849);
pub const DIVINE_SKH_CHOICE_CAPSULE_ICON_ID: i16 = 7223;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VipDragonBallSpec {
    pub star: u8,
    pub template_id: i16,
    pub source_dragon_ball_id: i16,
    pub icon_id: i16,
    pub name: &'static str,
    pub description: &'static str,
    pub option_id: i16,
    pub param: i32,
}

/// 7 viên Ngọc Rồng VIP (gấp đôi chỉ số Ngọc Rồng 1–7 sao thường, dùng cho ô Sao Pha Lê thứ 8).
pub const VIP_DRAGON_BALL_SPECS: [VipDragonBallSpec; 7] = [
    VipDragonBallSpec {
        star: 1,
        template_id: 1842,
        source_dragon_ball_id: 14,
        icon_id: 31980,
        name: "Ngọc Rồng 1 sao VIP",
        description: "Ngọc Rồng VIP rơi từ Boss Thế Giới. Dùng tại Bà Hạt Mít để nạm ô Sao Pha Lê thứ 8 (+4% Né đòn).",
        option_id: 108,
        param: 4,
    },
    VipDragonBallSpec {
        star: 2,
        template_id: 1843,
        source_dragon_ball_id: 15,
        icon_id: 31981,
        name: "Ngọc Rồng 2 sao VIP",
        description: "Ngọc Rồng VIP rơi từ Boss Thế Giới. Dùng tại Bà Hạt Mít để nạm ô Sao Pha Lê thứ 8 (Giáp +4%).",
        option_id: 94,
        param: 4,
    },
    VipDragonBallSpec {
        star: 3,
        template_id: 1844,
        source_dragon_ball_id: 16,
        icon_id: 31982,
        name: "Ngọc Rồng 3 sao VIP",
        description: "Ngọc Rồng VIP rơi từ Boss Thế Giới. Dùng tại Bà Hạt Mít để nạm ô Sao Pha Lê thứ 8 (+6% Sức đánh).",
        option_id: 50,
        param: 6,
    },
    VipDragonBallSpec {
        star: 4,
        template_id: 1845,
        source_dragon_ball_id: 17,
        icon_id: 31983,
        name: "Ngọc Rồng 4 sao VIP",
        description: "Ngọc Rồng VIP rơi từ Boss Thế Giới. Dùng tại Bà Hạt Mít để nạm ô Sao Pha Lê thứ 8 (+10% hồi KI/30s).",
        option_id: 81,
        param: 10,
    },
    VipDragonBallSpec {
        star: 5,
        template_id: 1846,
        source_dragon_ball_id: 18,
        icon_id: 31984,
        name: "Ngọc Rồng 5 sao VIP",
        description: "Ngọc Rồng VIP rơi từ Boss Thế Giới. Dùng tại Bà Hạt Mít để nạm ô Sao Pha Lê thứ 8 (+10% hồi HP/30s).",
        option_id: 80,
        param: 10,
    },
    VipDragonBallSpec {
        star: 6,
        template_id: 1847,
        source_dragon_ball_id: 19,
        icon_id: 31985,
        name: "Ngọc Rồng 6 sao VIP",
        description: "Ngọc Rồng VIP rơi từ Boss Thế Giới. Dùng tại Bà Hạt Mít để nạm ô Sao Pha Lê thứ 8 (+10% KI).",
        option_id: 103,
        param: 10,
    },
    VipDragonBallSpec {
        star: 7,
        template_id: 1848,
        source_dragon_ball_id: 20,
        icon_id: 31986,
        name: "Ngọc Rồng 7 sao VIP",
        description: "Ngọc Rồng VIP rơi từ Boss Thế Giới. Dùng tại Bà Hạt Mít để nạm ô Sao Pha Lê thứ 8 (+10% HP).",
        option_id: 77,
        param: 10,
    },
];

#[must_use]
pub const fn is_vip_dragon_ball(template_id: i16) -> bool {
    template_id >= VIP_DRAGON_BALL_FIRST_ID && template_id <= VIP_DRAGON_BALL_LAST_ID
}

#[must_use]
pub const fn vip_dragon_ball_spec(template_id: i16) -> Option<&'static VipDragonBallSpec> {
    if !is_vip_dragon_ball(template_id) {
        return None;
    }
    Some(&VIP_DRAGON_BALL_SPECS[(template_id - VIP_DRAGON_BALL_FIRST_ID) as usize])
}

#[must_use]
pub const fn vip_dragon_ball_option(template_id: i16) -> Option<ItemOption> {
    let Some(spec) = vip_dragon_ball_spec(template_id) else {
        return None;
    };
    Some(ItemOption {
        option_id: spec.option_id,
        param: spec.param,
    })
}

/// Canonical equipment template IDs `[Áo, Quần, Găng, Giầy, Nhẫn]` by planet (`0=Trái Đất, 1=Namếc, 2=Xayda`).
pub const DIVINE_GEAR_BY_PLANET: [[i16; 5]; 3] = [
    [555, 556, 562, 563, 561],
    [557, 558, 564, 565, 561],
    [559, 560, 566, 567, 561],
];

pub const DESTRUCTION_GEAR_BY_PLANET: [[i16; 5]; 3] = [
    [650, 651, 657, 658, 656],
    [652, 653, 659, 660, 656],
    [654, 655, 661, 662, 656],
];

pub const ANGEL_GEAR_BY_PLANET: [[i16; 5]; 3] = [
    [1048, 1051, 1054, 1057, 1060],
    [1049, 1052, 1055, 1058, 1061],
    [1050, 1053, 1056, 1059, 1062],
];

pub const GEAR_SLOT_LABELS: [&str; 5] = ["Áo", "Quần", "Găng", "Giầy", "Nhẫn"];

#[must_use]
pub const fn planet_index(gender: Gender) -> usize {
    match gender {
        Gender::Earth => 0,
        Gender::Namek => 1,
        Gender::Saiyan => 2,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ActivationSetChoice {
    pub label: &'static str,
    pub option_ids: &'static [i16],
}

/// Earth SKH choices (5 Earth sets incl. Thần Vũ Trụ Kaio for Kaioken + 2 universal sets).
pub const EARTH_SKH_CHOICES: [ActivationSetChoice; 7] = [
    ActivationSetChoice {
        label: "Thiên Xin Hăng",
        option_ids: &[127, 139],
    },
    ActivationSetChoice {
        label: "Kirin (QCKK)",
        option_ids: &[128, 140],
    },
    ActivationSetChoice {
        label: "Songoku (Kame)",
        option_ids: &[129, 141],
    },
    ActivationSetChoice {
        label: "KaioKen",
        option_ids: &[250, 253],
    },
    ActivationSetChoice {
        label: "Thần Kaio",
        option_ids: &[245, 246, 247, 248],
    },
    ActivationSetChoice {
        label: "Thần Beerus",
        option_ids: &[273, 274, 275, 276],
    },
    ActivationSetChoice {
        label: "Gohan",
        option_ids: &[233, 234],
    },
];

/// Namek SKH choices (5 Namek sets incl. Nail Namếc for Masenko + 2 universal sets).
pub const NAMEK_SKH_CHOICES: [ActivationSetChoice; 7] = [
    ActivationSetChoice {
        label: "Picolo",
        option_ids: &[130, 142],
    },
    ActivationSetChoice {
        label: "Ốc Tiêu (+KI)",
        option_ids: &[131, 143],
    },
    ActivationSetChoice {
        label: "Pikkoro Daimao",
        option_ids: &[132, 144],
    },
    ActivationSetChoice {
        label: "Liên Hoàn",
        option_ids: &[251, 254],
    },
    ActivationSetChoice {
        label: "Nail Namếc",
        option_ids: &[237, 238, 239, 240],
    },
    ActivationSetChoice {
        label: "Thần Beerus",
        option_ids: &[273, 274, 275, 276],
    },
    ActivationSetChoice {
        label: "Gohan",
        option_ids: &[233, 234],
    },
];

/// Saiyan SKH choices (4 Saiyan sets incl. Cađic M for Self-Destruct + 2 universal sets).
pub const SAIYAN_SKH_CHOICES: [ActivationSetChoice; 6] = [
    ActivationSetChoice {
        label: "Kakarot",
        option_ids: &[133, 136],
    },
    ActivationSetChoice {
        label: "Ca Đíc (Khỉ)",
        option_ids: &[134, 137],
    },
    ActivationSetChoice {
        label: "Nappa (+80% HP)",
        option_ids: &[135, 138],
    },
    ActivationSetChoice {
        label: "Cađic M (Bom)",
        option_ids: &[241, 242, 243, 244],
    },
    ActivationSetChoice {
        label: "Thần Beerus",
        option_ids: &[273, 274, 275, 276],
    },
    ActivationSetChoice {
        label: "Gohan",
        option_ids: &[233, 234],
    },
];

#[must_use]
pub const fn skh_choices_for_planet(planet: u8) -> &'static [ActivationSetChoice] {
    match planet {
        0 => &EARTH_SKH_CHOICES,
        1 => &NAMEK_SKH_CHOICES,
        _ => &SAIYAN_SKH_CHOICES,
    }
}
