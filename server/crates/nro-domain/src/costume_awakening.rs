use crate::{Gender, ItemOption, ItemStack, ItemTemplateId};

/// Consignable stone used at Bà Hạt Mít to reroll the 5 normal hidden lines on permanent event costumes.
pub const REFORGE_STONE_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1840);
pub const REFORGE_STONE_ICON_ID: i16 = 31_978;
pub const REFORGE_STONE_GOLD_BAR_COST: i64 = 5;

/// Consignable stone used at Bà Hạt Mít to awaken or reroll 1 Special Awakening line on permanent event costumes.
pub const AWAKENING_STONE_TEMPLATE_ID: ItemTemplateId = ItemTemplateId(1841);
pub const AWAKENING_STONE_ICON_ID: i16 = 31_979;
pub const AWAKENING_STONE_GOLD_BAR_COST: i64 = 10;

/// Event costume template IDs eligible (when permanent, i.e. without option 93) for Reforge & Awakening.
/// Add future seasonal event costume template IDs here.
pub const EVENT_COSTUME_TEMPLATE_IDS: &[i16] = &[
    922, 923, 924, // Goku / Pico / Ca Đíc Noel (permanent copies)
    1833, 1834, 1835, 1836, 1837, 1838, 1839, // 7 Trụ Cột Noel 2026
];

pub const SPECIAL_OPTION_FIRST_ID: i16 = 278;
pub const SPECIAL_OPTION_LAST_ID: i16 = 293;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpecialOptionSpec {
    pub option_id: i16,
    pub name: &'static str,
    pub min: i32,
    pub max: i32,
    /// Values >= `mythic_min` represent the top 10% tier and trigger a global server announcement.
    pub mythic_min: i32,
}

impl SpecialOptionSpec {
    #[must_use]
    pub const fn normal_max(self) -> i32 {
        let span = self.max - self.min;
        self.min + (span * 40) / 100
    }

    #[must_use]
    pub const fn rare_max(self) -> i32 {
        if self.mythic_min > self.min {
            self.mythic_min - 1
        } else {
            self.max
        }
    }

    #[must_use]
    pub fn format_value(self, param: i32) -> String {
        self.name.replace('#', &param.to_string())
    }
}

pub const EARTH_SPECIAL_OPTIONS: [SpecialOptionSpec; 4] = [
    SpecialOptionSpec {
        option_id: 278,
        name: "[Đặc biệt] +#% sát thương Kamejoko",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
    SpecialOptionSpec {
        option_id: 279,
        name: "[Đặc biệt] +#% sát thương Quả Cầu Kênh Khi",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
    SpecialOptionSpec {
        option_id: 280,
        name: "[Đặc biệt] +#% sát thương Kaioken",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
    SpecialOptionSpec {
        option_id: 281,
        name: "[Đặc biệt] +#% sát thương Đấm Dragon",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
];

pub const NAMEK_SPECIAL_OPTIONS: [SpecialOptionSpec; 4] = [
    SpecialOptionSpec {
        option_id: 282,
        name: "[Đặc biệt] +#% sát thương Liên Hoàn",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
    SpecialOptionSpec {
        option_id: 283,
        name: "[Đặc biệt] +#% sát thương Makankosappo",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
    SpecialOptionSpec {
        option_id: 284,
        name: "[Đặc biệt] +#% sát thương Đẻ Trứng",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
    SpecialOptionSpec {
        option_id: 285,
        name: "[Đặc biệt] +#% sát thương Đấm Demon",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
];

pub const SAIYAN_SPECIAL_OPTIONS: [SpecialOptionSpec; 5] = [
    SpecialOptionSpec {
        option_id: 286,
        name: "[Đặc biệt] +#% sát thương Tự Phát Nổ",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
    SpecialOptionSpec {
        option_id: 287,
        name: "[Đặc biệt] +#% sát thương Antomic",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
    SpecialOptionSpec {
        option_id: 288,
        name: "[Đặc biệt] +#% sát thương Đấm Galick",
        min: 50,
        max: 100,
        mythic_min: 90,
    },
    SpecialOptionSpec {
        option_id: 289,
        name: "[Đặc biệt] Giảm #% sát thương nhận vào",
        min: 15,
        max: 30,
        mythic_min: 28,
    },
    SpecialOptionSpec {
        option_id: 290,
        name: "[Đặc biệt] Đấm cộng thêm #% HP tối đa",
        min: 2,
        max: 5,
        mythic_min: 5,
    },
];

pub const SHARED_SPECIAL_OPTIONS: [SpecialOptionSpec; 3] = [
    SpecialOptionSpec {
        option_id: 291,
        name: "[Đặc biệt] +#% sát thương lên Boss",
        min: 25,
        max: 50,
        mythic_min: 46,
    },
    SpecialOptionSpec {
        option_id: 292,
        name: "[Đặc biệt] Giảm #% hồi chiêu kỹ năng",
        min: 15,
        max: 30,
        mythic_min: 28,
    },
    SpecialOptionSpec {
        option_id: 293,
        name: "[Đặc biệt] +#% sát thương chí mạng đặc biệt",
        min: 20,
        max: 40,
        mythic_min: 37,
    },
];

pub const ALL_SPECIAL_OPTIONS: [SpecialOptionSpec; 16] = [
    EARTH_SPECIAL_OPTIONS[0],
    EARTH_SPECIAL_OPTIONS[1],
    EARTH_SPECIAL_OPTIONS[2],
    EARTH_SPECIAL_OPTIONS[3],
    NAMEK_SPECIAL_OPTIONS[0],
    NAMEK_SPECIAL_OPTIONS[1],
    NAMEK_SPECIAL_OPTIONS[2],
    NAMEK_SPECIAL_OPTIONS[3],
    SAIYAN_SPECIAL_OPTIONS[0],
    SAIYAN_SPECIAL_OPTIONS[1],
    SAIYAN_SPECIAL_OPTIONS[2],
    SAIYAN_SPECIAL_OPTIONS[3],
    SAIYAN_SPECIAL_OPTIONS[4],
    SHARED_SPECIAL_OPTIONS[0],
    SHARED_SPECIAL_OPTIONS[1],
    SHARED_SPECIAL_OPTIONS[2],
];

#[must_use]
pub const fn is_special_awakening_option(option_id: i16) -> bool {
    option_id >= SPECIAL_OPTION_FIRST_ID && option_id <= SPECIAL_OPTION_LAST_ID
}

#[must_use]
pub fn special_option_spec(option_id: i16) -> Option<&'static SpecialOptionSpec> {
    ALL_SPECIAL_OPTIONS
        .iter()
        .find(|spec| spec.option_id == option_id)
}

#[must_use]
pub fn planet_special_options(gender: Gender) -> &'static [SpecialOptionSpec] {
    match gender {
        Gender::Earth => &EARTH_SPECIAL_OPTIONS,
        Gender::Namek => &NAMEK_SPECIAL_OPTIONS,
        Gender::Saiyan => &SAIYAN_SPECIAL_OPTIONS,
    }
}

#[must_use]
pub fn is_event_costume_template(template_id: ItemTemplateId) -> bool {
    EVENT_COSTUME_TEMPLATE_IDS.contains(&template_id.0)
}

#[must_use]
pub fn is_permanent_event_costume(item: &ItemStack) -> bool {
    is_event_costume_template(item.template_id)
        && !item.options.iter().any(|opt| opt.option_id == 93)
}

#[must_use]
pub fn current_special_option(item: &ItemStack) -> Option<ItemOption> {
    item.options
        .iter()
        .find(|opt| is_special_awakening_option(opt.option_id))
        .cloned()
}
