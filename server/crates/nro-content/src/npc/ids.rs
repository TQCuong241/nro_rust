use nro_domain::NpcTemplateId;

pub const ONG_GOHAN_NPC_ID: i16 = 0;
pub const ONG_MOORI_NPC_ID: i16 = 1;
pub const ONG_PARAGUS_NPC_ID: i16 = 2;
pub const BULMA_NPC_ID: i16 = 3;
pub const DENDE_NPC_ID: i16 = 4;
pub const APPULE_NPC_ID: i16 = 5;
pub const DR_DRIEF_NPC_ID: i16 = 6;
pub const BULMA_SHOP_NPC_ID: i16 = 7;
pub const DENDE_SHOP_NPC_ID: i16 = 8;
pub const APPULE_SHOP_NPC_ID: i16 = 9;
pub const CALICK_EARTH_NPC_ID: i16 = 10;
pub const CALICK_NAMEK_NPC_ID: i16 = 11;
pub const CALICK_SAIYAN_NPC_ID: i16 = 12;
pub const DAU_THAN_EARTH_NPC_ID: i16 = 13;
pub const KARIN_NPC_ID: i16 = 14;
pub const THUONG_DE_NPC_ID: i16 = 15;
pub const THAN_VU_TRU_NPC_ID: i16 = 20;
pub const QUY_LAO_KAME_NPC_ID: i16 = 17;
pub const TRUONG_LAO_GURU_NPC_ID: i16 = 18;
pub const VUA_VEGETA_NPC_ID: i16 = 19;
pub const URON_NPC_ID: i16 = 16;
pub const BA_HAT_MIT_NPC_ID: i16 = 21;
pub const RUONG_DO_NPC_ID: i16 = 3;
pub const DAU_THAN_NAMEK_NPC_ID: i16 = 23;
pub const GOKU_SSJ_EARTH_NPC_ID: i16 = 24;
pub const GOKU_SSJ_NAMEK_NPC_ID: i16 = 25;
pub const GOKU_SSJ_SAIYAN_NPC_ID: i16 = 26;
pub const LINH_CANH_NPC_ID: i16 = 27;
pub const GHI_DANH_NPC_ID: i16 = 28;
pub const LY_TIEU_NUONG_NPC_ID: i16 = 29;
pub const KY_GUI_NPC_ID: i16 = 30;
pub const QUA_TRUNG_NPC_ID: i16 = 31;
pub const QUOC_VUONG_NPC_ID: i16 = 32;
pub const NOI_BANH_NPC_ID: i16 = 33;
pub const TAPION_NPC_ID: i16 = 34;
pub const BULMA_THO_NPC_ID: i16 = 35;
pub const FIDE_NPC_ID: i16 = 36;
pub const BUNMA_TL_NPC_ID: i16 = 37;
pub const NGO_KHONG_NPC_ID: i16 = 48;
pub const DUONG_TANG_NPC_ID: i16 = 38;
pub const QUOC_VUONG_TRANH_NGOC_NPC_ID: i16 = 39;
pub const BILL_NPC_ID: i16 = 40;
pub const WHIS_NPC_ID: i16 = 41;
pub const JACO_NPC_ID: i16 = 42;
pub const TORI_BOT_NPC_ID: i16 = 43;
pub const OSIN_NPC_ID: i16 = 44;
pub const BO_MONG_NPC_ID: i16 = 45;
pub const RONG_1_SAO_NPC_ID: i16 = 46;
pub const RONG_2_SAO_NPC_ID: i16 = 47;
pub const RONG_3_SAO_NPC_ID: i16 = 48;
pub const RONG_4_SAO_NPC_ID: i16 = 49;
pub const RONG_5_SAO_NPC_ID: i16 = 50;
pub const RONG_6_SAO_NPC_ID: i16 = 51;
pub const RONG_7_SAO_NPC_ID: i16 = 52;
pub const RONG_OMEGA_NPC_ID: i16 = 53;
pub const BABIDAY_NPC_ID: i16 = 54;
pub const THAN_VU_TRU_KAIO_NPC_ID: i16 = 55;
pub const GHI_DANH_TOURNAMENT_NPC_ID: i16 = 56;
pub const TRONG_TAI_NPC_ID: i16 = 57;
pub const BULMA_TUONG_LAI_NPC_ID: i16 = 58;
pub const BARDOCK_NPC_ID: i16 = 59;
pub const POTAGE_NPC_ID: i16 = 60;
pub const MR_POPO_NPC_ID: i16 = 61;
pub const TO_SU_KAIO_NPC_ID: i16 = 62;
pub const GIU_MA_DAU_BO_NPC_ID: i16 = 63;
pub const MAGIC_TREE_NPC_ID: i16 = 64;
pub const MABU_EGG_SPECIAL_NPC_ID: i16 = 65;

#[must_use]
pub fn is_valid_npc_id(npc_id: i16) -> bool {
    (0..=65).contains(&npc_id)
}

#[must_use]
pub fn template_id(npc_id: i16) -> NpcTemplateId {
    NpcTemplateId(npc_id)
}
