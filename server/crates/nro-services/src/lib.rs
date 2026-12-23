//! Application services orchestrating protocol, domain, world, and repositories.

pub mod npc;

mod auth;
mod bootstrap_packets;
mod chat_packets;
mod clan_donation;
mod consignment;
mod detailed_stats;
mod economy;
pub use detailed_stats::encode_detailed_stats;
pub mod energy_recharge;
mod input_packets;
mod intrinsic;
mod item_transfer;
mod item_use;
pub use item_use::test_game;
mod mabu_egg;
mod magic_tree;
pub mod map_equipment_drops;
mod map_geometry;
mod map_items;
mod mob_drops;
pub mod mob_farm;
mod mob_progression;
mod npc_packets;
mod pet_fusion;
mod pet_progression;
mod player_packets;
mod player_progression;
pub mod radar;
mod shop_packets;
mod skill_upgrade;
mod social;
mod task_directions;
mod task_packets;
mod tickets;
mod trade;
mod world_packets;

pub use auth::{AuthService, CreatePlayerOutcome, LoginOutcome};
pub use bootstrap_packets::{
    DATA_VERSION, GameVersions, ITEM_VERSION, MAP_VERSION, MAX_SMALL_VERSION, RESOURCE_VERSION,
    SKILL_VERSION, encode_background_data, encode_background_versions, encode_captions,
    encode_data_update, encode_data_update_with, encode_effect_template, encode_game_versions,
    encode_game_versions_with, encode_icon_template, encode_icon_template_hd, encode_image_by_name,
    encode_image_by_name_hd,
    encode_item_background_template, encode_item_updates, encode_item_updates_with,
    encode_login_bootstrap, encode_login_bootstrap_with, encode_map_template, encode_map_update,
    encode_map_update_with, encode_mob_template, encode_resource_data,
    encode_resource_data_complete, encode_resource_data_complete_with, encode_resource_data_retry,
    encode_resource_data_with, encode_resource_size, encode_resource_version,
    encode_resource_version_with, encode_server_list, encode_skill_update,
    encode_skill_update_with, encode_small_versions, encode_tile_set_info, stream_resource_data,
    stream_resource_data_with,
};
pub use chat_packets::{
    encode_global_chat, encode_private_chat, encode_zone_chat, normalize_global_chat_text,
    private_chat_is_spam,
};
pub use clan_donation::{ClanDonationError, ClanDonationOutcome, donate_clan_pea};
pub use consignment::{
    CONSIGNMENT_BUMP_PRICE, CONSIGNMENT_COMMAND, CONSIGNMENT_LISTING_FEE_GEMS,
    CONSIGNMENT_MAX_QUANTITY, CONSIGNMENT_MIN_POWER, CONSIGNMENT_PAGE_SIZE,
    CONSIGNMENT_SELLER_FEE_PERCENT, CONSIGNMENT_SHOP_COMMAND, CONSIGNMENT_TAB_NAMES,
    ConsignmentCurrency, ConsignmentError, ConsignmentListing, ConsignmentMarket,
    NewConsignmentListing, consignment_quantity_limit, encode_consignment_page,
    encode_consignment_shop, item_can_consign, tab_for_item_type,
};
pub use economy::EconomyService;
pub use energy_recharge::{
    EnergyRechargeSession, MAX_RECHARGE_TICKS, RECHARGE_TICK_INTERVAL, RECHARGE_TICK_INTERVAL_MS,
    RechargeStepResult, calculate_tick_recovery, charge_percent, chat_message, is_vitals_full,
    should_chat,
};
pub use input_packets::{InputFieldKind, encode_input_form};
pub use intrinsic::{
    FRAGMENT_GEM_PRICE, FRAGMENT_GOLD_PRICE, FRAGMENT_ITEM_TEMPLATE_IDS, FRAGMENT_LOCK_GEM_COST,
    FRAGMENT_REROLL_GEM_COST, FRAGMENT_REROLL_GOLD_COST, FragmentEquipOutcome, FragmentRerollMode,
    FragmentRerollOutcome, FragmentSlot, INTRINSIC_MENU_NPC_ID, INTRINSIC_MIN_POWER,
    INTRINSIC_VIP_GEM_COST, IntrinsicError, IntrinsicPayment, IntrinsicRollOutcome,
    TECHNIQUE_CORE_GOLD_COST, TECHNIQUE_CORES, TechniqueError, equip_fragment_item,
    format_fragment_percent, fragment_affix_description, fragment_quality_name,
    fragment_slot_for_template, fragment_slot_icon, fragment_slot_name, fragment_stat_name,
    fragment_template_id, intrinsic_description, intrinsic_gold_cost, intrinsic_name,
    intrinsic_templates_for_gender, migrate_legacy_intrinsic, reroll_intrinsic,
    reroll_technique_fragment, roll_fragment_item_options, select_technique_core,
    technique_bonuses_description, technique_core_description, technique_core_icon,
    technique_core_name, toggle_fragment_lock, unequip_fragment_item,
};
pub use item_transfer::{
    ItemTransferError, ItemTransferKind, ItemTransferOutcome, add_item, compact_slots,
    transfer_item,
};
pub use item_use::{
    ActivationSetBoxOutcome, ActiveTimedItemState, AutoTrainingOutcome, BagItemSelection,
    BeanPackOutcome, DivineSetBoxOutcome, DivineSkhChoiceCapsuleOutcome, GOLD_BAR_TEMPLATE_ID, GOLD_PER_BAR, GoldBarUseAmount,
    GoldBarUseOutcome, ItemDiscardOutcome, ItemUseError, ItemUseOutcome, KRAI_CAPSULE_TEMPLATE_ID,
    KRAI_CURRENCY_TEMPLATE_ID, KraiCapsuleOutcome, MYSTERIOUS_CAPSULE_TEMPLATE_ID,
    MysteriousCapsuleOutcome, NormalPetChangeOutcome, PetSkillReplacementBoxOutcome,
    PetSkillReplacementOutcome, PetSkillUpgradeOutcome, PlayerItemContainer,
    ROAST_CHICKEN_TEMPLATE_ID, RandomRewardBoxOutcome, SantaConsumableOutcome,
    SatellitePlacementOutcome, SkillBookOutcome, SuperDivineWaterOutcome, TimedItemStateKey,
    TimedItemUseOutcome, active_timed_item_states, bean_pack_reward, change_normal_pet,
    consume_generic_bag_item, consume_pet_senzu_bean, discard_item, discard_item_name,
    is_random_reward_box_template, is_timed_item_template, learn_skill_book,
    noel_gear, open_activation_set_box, open_bean_pack, open_divine_set_box,
    open_divine_skh_choice_capsule, open_krai_capsule,
    open_mysterious_capsule, open_pet_skill_replacement_box, open_random_reward_box,
    pet_skill_book_index, pet_skill_replacement_index, place_satellite_bag_item, replace_pet_skill,
    selected_bag_item_slot, selected_bag_item_template_id, selected_bag_item_type,
    toggle_auto_training, upgrade_pet_skill, use_bag_item, use_gold_bars, use_santa_consumable,
    use_super_divine_water, use_timed_bag_item,
};
pub use mabu_egg::{
    MABU_HATCH_REQUIRED_PET_POWER, MabuHatchError, MabuHatchOutcome, replace_pet_with_mabu,
    validate_mabu_hatch_pet,
};
pub use magic_tree::{
    MAGIC_TREE_NPC_ID, MagicTreeError, MagicTreeHarvestOutcome, MagicTreeMenu,
    cancel_magic_tree_upgrade, encode_magic_tree_harvest, encode_magic_tree_menu,
    encode_magic_tree_state, fast_respawn_magic_tree, fast_upgrade_magic_tree, harvest_magic_tree,
    magic_tree_menu, refresh_magic_tree, start_magic_tree_upgrade,
};
pub use map_geometry::{MapGeometry, MapGeometryCache};
pub use map_items::{
    MapItemPickupError, MapItemPickupOutcome, MapItemPlayerUpdate, deliver_map_item,
    encode_map_item_pickup,
};
pub use mob_drops::{
    MobDropContext, MobDropOutcome, MobDropPlacement, MobDropSpec, killer_has_equipped_option,
    roll_mob_drops, roll_mob_drops_with_rate, roll_mob_drops_with_rates,
};
pub use mob_progression::{
    MobProgressionModifiers, MobProgressionOutcome, MobProgressionSource, PetProgressionOutcome,
    apply_mob_progression, apply_pet_mob_progression, encode_power_potential_gain,
};
pub use npc_packets::{
    TUTORIAL_NPC_CON_MEO, encode_combine_fail, encode_combine_info, encode_combine_success,
    encode_hide_wait_dialog, encode_mabu_battle_percent, encode_mabu_battle_points,
    encode_mabu_egg_removed, encode_mabu_egg_status, encode_npc_menu, encode_open_tab_combine,
    encode_tutorial,
};
pub use pet_fusion::{
    HtvvOutcome, PET_FUSION_DURATION_MS, PET_FUSION_TYPE, PET_PORATA_FUSION_TYPE,
    PET_PORATA2_FUSION_TYPE, PET_UNFUSION_COOLDOWN_MS, PetFusionError, PetFusionOutcome,
    absorb_pet_with_htvv, begin_pet_fusion, begin_porata_fusion, begin_porata2_fusion,
    encode_fusion_effect, encode_fusion_item_time, encode_htvv_potential_gain, finish_pet_fusion,
    fusion_item_icon,
};
pub use pet_progression::{
    PET_AUTO_STAT_ROUNDS, PetTrainingOutcome, PreparedPetProgression, advance_pet_progression,
    prepare_pet_progression,
};
pub use player_packets::{
    AchievementEntry, COMBAT_FLAG_COUNT, ClanMessagePacket, TopEntry, encode_achievement_list,
    encode_auto_training_status, encode_call_dragon_appear, encode_call_dragon_depart,
    encode_capsule_map_list, encode_chienlinh, encode_clan_id,
    encode_clan_invite, encode_clan_list, encode_clan_member_list, encode_clan_message,
    encode_clear_map, encode_client_ready, encode_client_ready_with_items,
    encode_combat_flag_entity, encode_combat_flag_icon, encode_combat_flag_menu,
    encode_compacted_item_bag_update, encode_create_character_prompt, encode_create_clan_flags,
    encode_currency, encode_empty_clan_list, encode_flag_bag, encode_flag_bag_value,
    encode_have_pet, encode_hide_npc, encode_icon_effect_flag, encode_icon_flag_choose,
    encode_intrinsic_info, encode_intrinsic_list, encode_item_action_confirmation,
    encode_item_bag_update, encode_item_body_update, encode_item_box_update, encode_item_time,
    encode_login_failed, encode_login_player_state, encode_lucky_spin_result, encode_map_info,
    encode_map_info_with_items,
    encode_map_info_with_items_and_transport, encode_max_stamina, encode_monkey_presence,
    encode_my_clan, encode_my_clan_with_messages, encode_my_clan_with_progress, encode_nang_dong,
    encode_no_clan, encode_notice, encode_ok_notice, encode_open_item_box, encode_open_item_effect,
    encode_pet_ate_bean, encode_pet_aura, encode_pet_base_stats, encode_pet_detail,
    encode_pet_follow, encode_pet_information, encode_player_appearance, encode_player_ate_bean,
    encode_player_aura, encode_player_data, encode_player_death, encode_player_death_observer,
    encode_player_effect, encode_player_exit, encode_player_hp, encode_player_hp_mp_money,
    encode_player_hp_observer, encode_player_menu, encode_player_move, encode_player_mp,
    encode_player_presence, encode_player_presence_with_targeting,
    encode_player_presence_with_targeting_and_transport, encode_player_speed,
    encode_player_stamina, encode_player_stats, encode_player_submenu, encode_remove_player_effect,
    encode_server_notification, encode_skill_book_result, encode_skill_shortcuts,
    encode_spaceship_arrival, encode_start_charge, encode_stop_charge, encode_supported_item_times,
    encode_technique_info, encode_technique_list, encode_time_transport, encode_top_list,
    encode_top_rank, encode_zone_list, equipped_pet_follow, equipped_player_effects,
    equipped_player_parts, format_clan_power, java_npc_visible_to_player, pet_aura,
    player_appearance_parts,
};
pub use player_progression::{
    PetPointStat, PetPointUpgradeError, PetPointUpgradeOutcome, PointUpgradeError,
    PointUpgradeOutcome, increase_pet_point, increase_player_point,
};
pub use shop_packets::{encode_sell_confirmation, encode_shop};
pub use skill_upgrade::{
    SkillUpgradeError, SkillUpgradeOutcome, upgrade_pet_skill_with_gems,
    upgrade_player_skill_with_gems,
};
pub use social::{
    ENEMY_COMMAND, EnemyRequest, FRIEND_COMMAND, FriendRequest, MAX_SOCIAL_CONTACTS,
    SocialMutationError, accept_friend, add_enemy, encode_enemy_list, encode_enemy_wait_closed,
    encode_friend_list, encode_friend_removed, format_social_power, remove_enemy, remove_friend,
    social_contact_from_player, validate_make_friend, validate_revenge,
};
pub use task_directions::{
    TaskDirectionContext, task_direction_hint, task_direction_hint_with_map_width,
};
pub use task_packets::{
    TaskProgressUpdate, advance_encounter_tau_pay_pay_task, advance_get_item_box_task,
    advance_go_to_map_task, advance_join_clan_task,
    advance_kill_boss_task, advance_kill_mob_task, advance_kill_player_task,
    advance_magic_tree_confirm_task, advance_pick_item_task, advance_power_task, task_delivery,
    advance_arena_task, advance_talk_npc_task, advance_use_item_task, advance_use_potential_task, encode_main_task,
    encode_next_sub_task, encode_task_count_update, talk_npc_task_dialogue,
};
pub use tickets::merge_good_child_ticket_stacks;
pub use trade::{
    TRADE_MAX_QUANTITY, TradeError, TradeOffer, TradeOfferedItem, TradeRequest, encode_trade_close,
    encode_trade_invite, encode_trade_locked, encode_trade_open, encode_trade_remove,
    execute_player_trade, prepare_trade_item, validate_trade_offer,
};
pub use world_packets::{
    TargetedMessage, encode_companion_presence, encode_pet_appearance, encode_pet_presence,
    encode_pet_presence_messages, encode_targeted_world_response, encode_targeted_world_update,
    encode_world_response,
};

use nro_domain::{
    ItemOption, ItemTemplateId,
    van_hon_phien::{
        BANNER_TEMPLATE_ID, KILL_COUNT_OPTION_ID, PROGRESS_OPTION_ID, kill_count_from_options,
    },
};
use nro_protocol::{Command, Message, MessageReader, ProtocolError};
use std::fmt;

fn public_item_options_for_item(
    template_id: ItemTemplateId,
    options: &[ItemOption],
) -> Vec<ItemOption> {
    let mut visible: Vec<ItemOption> = options
        .iter()
        .filter(|option| {
            option.option_id != KILL_COUNT_OPTION_ID && option.option_id != PROGRESS_OPTION_ID
        })
        .cloned()
        .collect();
    if template_id == BANNER_TEMPLATE_ID {
        visible.push(ItemOption {
            option_id: PROGRESS_OPTION_ID,
            param: kill_count_from_options(options),
        });
    }
    visible
}

#[cfg(test)]
mod wide_economy_tests;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClientProfile {
    pub client_type: i8,
    pub zoom_level: i8,
    pub is_gprs: bool,
    pub width: i32,
    pub height: i32,
    pub is_qwerty: bool,
    pub is_touch: bool,
    pub platform: String,
}

impl ClientProfile {
    #[must_use]
    pub fn supports_extended_item_options(&self) -> bool {
        self.platform
            .split('|')
            .skip(2)
            .any(|capability| capability == "options16")
    }

    #[must_use]
    pub fn supports_wide_stats(&self) -> bool {
        self.platform
            .split('|')
            .skip(2)
            .any(|capability| capability == "stats64")
    }

    #[must_use]
    pub fn supports_wide_economy(&self) -> bool {
        self.platform
            .split('|')
            .skip(2)
            .any(|capability| capability == "economy64")
    }

    #[must_use]
    pub fn supports_hd_icons(&self) -> bool {
        self.platform
            .split('|')
            .skip(2)
            .any(|capability| capability == "hdicons")
    }

    #[must_use]
    pub fn supports_boss_radar(&self) -> bool {
        self.platform
            .split('|')
            .skip(2)
            .any(|capability| capability == "bossradar")
    }

    #[must_use]
    pub fn supports_boss_timers(&self) -> bool {
        self.platform
            .split('|')
            .skip(2)
            .any(|cap| cap == "bosstimers")
    }

    #[must_use]
    pub fn supports_boss_icons(&self) -> bool {
        self.platform
            .split('|')
            .skip(2)
            .any(|cap| cap == "bossicons")
    }

    #[must_use]
    pub fn supports_auto_crystal_menu(&self) -> bool {
        self.platform
            .split('|')
            .skip(2)
            .any(|capability| capability == "autocrystalmenu")
    }

    #[must_use]
    pub fn version_code(&self) -> u16 {
        let version = self.platform.split('|').nth(1).unwrap_or(&self.platform);
        version
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap_or_default()
    }

    #[must_use]
    pub fn asset_zoom_level(&self) -> u8 {
        u8::try_from(self.zoom_level)
            .ok()
            .filter(|zoom| (1..=4).contains(zoom))
            .unwrap_or(1)
    }
}

/// A legacy client feature whose payload is recognized but not handled by the
/// Rust server yet.
///
/// Requests for these features intentionally discard their complete payload at
/// the protocol boundary. This keeps credentials, codes, and free-form input
/// out of [`ClientRequest`] debug output while allowing the runtime to reject
/// the feature explicitly instead of treating it as an unknown command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnavailableClientFeature {
    Registration,
    Radar,
    LuckySpin,
    Achievement,
    SuperRank,
}

#[derive(Clone, Eq, PartialEq)]
pub struct TypedInputSubmission {
    values: Vec<String>,
}

impl TypedInputSubmission {
    #[must_use]
    pub fn values(&self) -> &[String] {
        &self.values
    }
}

impl fmt::Debug for TypedInputSubmission {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TypedInputSubmission")
            .field("field_count", &self.values.len())
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClientRequest {
    Handshake,
    DetailedStats {
        pet: bool,
    },
    ClientProfile(ClientProfile),
    Login {
        username: String,
        password: String,
    },
    CreateCharacter {
        name: String,
        gender: i8,
        hair: i8,
    },
    DataUpdate,
    ResourceVersion,
    ResourceSize,
    ResourceData,
    ResourceDataComplete,
    Login2,
    RegisterAccount {
        username: String,
        password: String,
    },
    IconTemplate {
        id: i32,
    },
    ImageByName {
        name: String,
    },
    EffectTemplate {
        id: i16,
    },
    ItemBackgroundTemplate {
        id: i16,
    },
    MapUpdate,
    SkillUpdate,
    SkillShortcuts {
        values: [i8; 10],
    },
    ItemUpdate,
    Captions {
        gender: i8,
    },
    MapTemplate {
        map_id: u8,
    },
    ClientReady,
    PetInfo,
    Radar {
        card_id: Option<i16>,
    },
    PetStatus {
        status: i8,
    },
    OpenIntrinsicMenu,
    OpenCombatFlagMenu,
    ChooseCombatFlag {
        flag: i8,
    },
    ConsignmentList {
        slot: i16,
        money_type: i8,
        price: i64,
        quantity: i64,
    },
    ConsignmentClaim {
        action: i8,
        listing_id: i16,
    },
    ConsignmentBuy {
        listing_id: i16,
    },
    ConsignmentPage {
        tab: i8,
        page: i8,
    },
    ConsignmentBump {
        listing_id: i16,
    },
    MobTemplate {
        mob_id: u8,
    },
    FinishUpdate,
    FinishLoadMap,
    RequestPean,
    Move {
        mode: i8,
        x: i16,
        y: Option<i16>,
    },
    PickMapItem {
        item_id: i16,
    },
    OpenZoneList,
    BossRadarRefresh,
    LuckySpin {
        mode: u8,
        count: u8,
    },
    ChangeZone {
        zone: i8,
    },
    ChooseCapsuleMap {
        index: i8,
    },
    ChangeMapWaypoint,
    CompleteTransport,
    Revive,
    ReturnHome,
    AttackMob {
        mob_index: i8,
        master_id: Option<i32>,
    },
    AttackPlayer {
        player_id: i32,
    },
    SkillNotFocus {
        status: i8,
        skill_id: i16,
        dx: Option<i16>,
        dy: Option<i16>,
        dir: Option<i8>,
        x: Option<i16>,
        y: Option<i16>,
    },
    SelectSkill {
        template_id: i16,
    },
    IncreasePoint {
        stat_type: i8,
        point: i16,
    },
    IncreasePetPoint {
        stat_type: i8,
        point: i16,
    },
    UpgradeSkill {
        skill_slot: i8,
        quoted_cost: i16,
    },
    UpgradePetSkill {
        skill_slot: i8,
        quoted_cost: i16,
    },
    /// The legacy command carries a six-digit code. The decoder deliberately
    /// discards it so secrets never enter request debug logs while the toggle
    /// flow remains unavailable in Rust.
    ManageAccountProtection,
    TypedInput(TypedInputSubmission),
    ClanList {
        search: String,
    },
    CreateClanFlags,
    CreateClanAccept {
        img_id: u8,
        name: String,
    },
    ClanMemberList {
        clan_id: i32,
    },
    MyClan,
    ClanChat {
        text: String,
    },
    ClanAskForPea,
    ClanDonate {
        message_id: i32,
    },
    ClanAskForJoin {
        clan_id: i32,
    },
    ClanInvitePlayer {
        player_id: i32,
    },
    ClanAcceptInvite {
        clan_id: i32,
    },
    ClanJoinDecision {
        message_id: i32,
        action: i8,
    },
    LeaveClan,
    IconFlagChoose {
        flag_id: u8,
    },
    IconEffectFlag {
        flag_id: u8,
    },
    PlayerMenu {
        player_id: i32,
    },
    PlayerSubMenu {
        player_id: i32,
        menu_id: i16,
    },
    OpenNpcMenu {
        npc_id: i16,
    },
    ConfirmNpcMenu {
        npc_id: i16,
        selection: i8,
    },
    MagicTree {
        action: i8,
    },
    Combine {
        action: i8,
        item_indices: Vec<i8>,
    },
    AutoCrystalCombine {
        target_stars: u8,
        items: Vec<(i8, i16)>,
    },
    BuyShopItem {
        purchase_type: i8,
        template_id: i16,
    },
    SellItem {
        action: i8,
        container: i8,
        slot: i16,
    },
    ZoneChat {
        text: String,
    },
    GlobalChat {
        text: String,
    },
    PrivateChat {
        player_id: i32,
        text: String,
    },
    TransferItem {
        transfer_type: i8,
        slot: i8,
    },
    UseBagItem {
        action: i8,
        container: i8,
        slot: i8,
        template_id: Option<i16>,
    },
    Friend(FriendRequest),
    Enemy(EnemyRequest),
    Trade(TradeRequest),
    UnavailableFeature(UnavailableClientFeature),
    Unknown(Message),
}

#[allow(clippy::too_many_lines)] // Keep the command matrix readable beside Java command IDs.
pub fn decode_request(message: Message) -> Result<ClientRequest, ServiceError> {
    decode_request_with_economy(message, false)
}

pub fn decode_request_with_economy(
    message: Message,
    wide_economy: bool,
) -> Result<ClientRequest, ServiceError> {
    let mut reader = message.reader();
    match Command(message.command) {
        Command::HANDSHAKE => Ok(ClientRequest::Handshake),
        Command::LOGIN => match decode_login(&mut reader)? {
            Some(request) => Ok(request),
            None => Ok(ClientRequest::Unknown(message)),
        },
        Command::CREATE_CHARACTER => match decode_create_character(&mut reader)? {
            Some(request) => Ok(request),
            None => Ok(ClientRequest::Unknown(message)),
        },
        Command(111) => {
            let subject = reader.read_u8()?;
            if subject > 1 || reader.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame("invalid detailed stats subject").into());
            }
            Ok(ClientRequest::DetailedStats { pet: subject == 1 })
        }
        Command(-87) => Ok(ClientRequest::DataUpdate),
        Command(-113) => Ok(ClientRequest::SkillShortcuts {
            values: decode_skill_shortcuts(&mut reader)?,
        }),
        Command(-74) => match decode_resource_request(&mut reader)? {
            Some(request) => Ok(request),
            None => Ok(ClientRequest::Unknown(message)),
        },
        Command(-67) => Ok(ClientRequest::IconTemplate {
            id: reader.read_i32()?,
        }),
        Command(66) => Ok(ClientRequest::ImageByName {
            name: reader.read_utf()?,
        }),
        Command(-66) => Ok(ClientRequest::EffectTemplate {
            id: reader.read_i16()?,
        }),
        Command(-32) => Ok(ClientRequest::ItemBackgroundTemplate {
            id: reader.read_i16()?,
        }),
        Command(-111) => Ok(ClientRequest::Unknown(message)),
        Command::CAPTION => Ok(ClientRequest::Captions {
            gender: reader.read_i8()?,
        }),
        Command(11) => Ok(ClientRequest::MobTemplate {
            mob_id: reader.read_u8()?,
        }),
        Command::FINISH_UPDATE => Ok(ClientRequest::FinishUpdate),
        Command::FINISH_LOAD_MAP => Ok(ClientRequest::FinishLoadMap),
        Command(-114) => Ok(ClientRequest::RequestPean),
        Command::PET_INFO => Ok(ClientRequest::PetInfo),
        Command::PET_STATUS => Ok(ClientRequest::PetStatus {
            status: reader.read_i8()?,
        }),
        Command(112) => Ok(ClientRequest::OpenIntrinsicMenu),
        Command(-103) => match decode_combat_flag_request(&mut reader)? {
            Some(request) => Ok(request),
            None => Ok(ClientRequest::Unknown(message)),
        },
        Command(-104) => {
            let _protection_code = reader.read_i32()?;
            if reader.remaining() != 0 {
                return Err(ProtocolError::InvalidFrame(
                    "account protection request has trailing payload",
                )
                .into());
            }
            Ok(ClientRequest::ManageAccountProtection)
        }
        Command(-101) => Ok(ClientRequest::Login2),
        Command(42) => decode_register_account(&mut reader),
        Command(-125) => decode_typed_input(&mut reader),
        Command(127) => radar::decode_request(&mut reader),
        Command::BOSS_RADAR if message.payload.is_empty() => Ok(ClientRequest::BossRadarRefresh),
        Command(-127) => {
            let mode = if reader.remaining() > 0 {
                reader.read_u8()?
            } else {
                0
            };
            let count = if reader.remaining() > 0 {
                reader.read_u8()?
            } else {
                1
            };
            Ok(ClientRequest::LuckySpin { mode, count })
        }
        Command(-76) => Ok(decode_unavailable_feature(
            &mut reader,
            UnavailableClientFeature::Achievement,
        )),
        Command(-118) => Ok(decode_unavailable_feature(
            &mut reader,
            UnavailableClientFeature::SuperRank,
        )),
        Command(-86) => match decode_trade_request(&mut reader, wide_economy)? {
            Some(request) => Ok(ClientRequest::Trade(request)),
            None => Ok(ClientRequest::Unknown(message)),
        },
        Command(-54) => {
            let message_id = reader.read_i32()?;
            if reader.remaining() != 0 {
                return Err(
                    ProtocolError::InvalidFrame("clan donation has trailing payload").into(),
                );
            }
            Ok(ClientRequest::ClanDonate { message_id })
        }
        Command(-100) => match decode_consignment_request(&mut reader, wide_economy)? {
            Some(request) => Ok(request),
            None => Ok(ClientRequest::Unknown(message)),
        },
        Command::MOVE => Ok(ClientRequest::Move {
            mode: reader.read_i8()?,
            x: reader.read_i16()?,
            y: (reader.remaining() >= 2)
                .then(|| reader.read_i16())
                .transpose()?,
        }),
        Command(-20) => Ok(ClientRequest::PickMapItem {
            item_id: reader.read_i16()?,
        }),
        Command(29) => Ok(ClientRequest::OpenZoneList),
        Command::CHANGE_ZONE => Ok(ClientRequest::ChangeZone {
            zone: reader.read_i8()?,
        }),
        Command(-91) => Ok(ClientRequest::ChooseCapsuleMap {
            index: reader.read_i8()?,
        }),
        Command(-33 | -23) => Ok(ClientRequest::ChangeMapWaypoint),
        Command(-105) => Ok(ClientRequest::CompleteTransport),
        Command(-16) => Ok(ClientRequest::Revive),
        Command::RETURN_HOME => Ok(ClientRequest::ReturnHome),
        Command::ATTACK_MOB => {
            let mob_index = reader.read_i8()?;
            let master_id = (mob_index == -1).then(|| reader.read_i32()).transpose()?;
            Ok(ClientRequest::AttackMob {
                mob_index,
                master_id,
            })
        }
        Command::ATTACK_PLAYER => Ok(ClientRequest::AttackPlayer {
            player_id: reader.read_i32()?,
        }),
        Command(-45) => {
            let status = reader.read_i8()?;
            let (skill_id, dx, dy, dir, x, y) = if status == 20 {
                let skill_id = i16::from(reader.read_i8()?);
                let dx = Some(reader.read_i16()?);
                let dy = Some(reader.read_i16()?);
                let dir = Some(reader.read_i8()?);
                let x = Some(reader.read_i16()?);
                let y = Some(reader.read_i16()?);
                (skill_id, dx, dy, dir, x, y)
            } else if reader.remaining() >= 2 {
                (reader.read_i16()?, None, None, None, None, None)
            } else if reader.remaining() >= 1 {
                (i16::from(reader.read_i8()?), None, None, None, None, None)
            } else {
                (-1, None, None, None, None, None)
            };
            Ok(ClientRequest::SkillNotFocus {
                status,
                skill_id,
                dx,
                dy,
                dir,
                x,
                y,
            })
        }
        Command::SELECT_SKILL => Ok(ClientRequest::SelectSkill {
            template_id: reader.read_i16()?,
        }),
        Command(-30) => match decode_player_subcommand(&mut reader)? {
            Some(request) => Ok(request),
            None => Ok(ClientRequest::Unknown(message)),
        },
        Command(-46) => match reader.read_i8()? {
            1 => Ok(ClientRequest::CreateClanFlags),
            2 => Ok(ClientRequest::CreateClanAccept {
                img_id: reader.read_u8()?,
                name: reader.read_utf()?,
            }),
            _ => Ok(ClientRequest::Unknown(message)),
        },
        Command(-47) => Ok(ClientRequest::ClanList {
            search: reader.read_utf()?,
        }),
        Command(-49) => {
            let message_id = reader.read_i32()?;
            let action = reader.read_i8()?;
            if reader.remaining() != 0 {
                return Err(
                    ProtocolError::InvalidFrame("clan join decision has trailing payload").into(),
                );
            }
            Ok(ClientRequest::ClanJoinDecision { message_id, action })
        }
        Command(-50) => Ok(ClientRequest::ClanMemberList {
            clan_id: reader.read_i32()?,
        }),
        Command(-51) => match reader.read_i8()? {
            0 => Ok(ClientRequest::ClanChat {
                text: reader.read_utf()?,
            }),
            1 if reader.remaining() == 0 => Ok(ClientRequest::ClanAskForPea),
            1 => Err(ProtocolError::InvalidFrame("clan pea request has trailing payload").into()),
            2 => Ok(ClientRequest::ClanAskForJoin {
                clan_id: reader.read_i32()?,
            }),
            _ => Ok(ClientRequest::Unknown(message)),
        },
        Command(-57) => match reader.read_i8()? {
            0 => Ok(ClientRequest::ClanInvitePlayer {
                player_id: reader.read_i32()?,
            }),
            1 => Ok(ClientRequest::ClanAcceptInvite {
                clan_id: reader.read_i32()?,
            }),
            _ => Ok(ClientRequest::Unknown(message)),
        },
        Command(-53) => Ok(ClientRequest::MyClan),
        Command(-55) => Ok(ClientRequest::LeaveClan),
        Command(-62) => Ok(ClientRequest::IconFlagChoose {
            flag_id: reader.read_u8()?,
        }),
        Command(-63) => Ok(ClientRequest::IconEffectFlag {
            flag_id: reader.read_u8()?,
        }),
        Command(-79) => Ok(ClientRequest::PlayerMenu {
            player_id: reader.read_i32()?,
        }),
        Command(FRIEND_COMMAND) => match social::decode_friend_request(&mut reader)? {
            Some(request) => Ok(ClientRequest::Friend(request)),
            None => Ok(ClientRequest::Unknown(message)),
        },
        Command(ENEMY_COMMAND) => match social::decode_enemy_request(&mut reader)? {
            Some(request) => Ok(ClientRequest::Enemy(request)),
            None => Ok(ClientRequest::Unknown(message)),
        },
        Command::OPEN_NPC_MENU => Ok(ClientRequest::OpenNpcMenu {
            npc_id: reader.read_i16()?,
        }),
        Command::CONFIRM_NPC_MENU => Ok(ClientRequest::ConfirmNpcMenu {
            npc_id: reader.read_i16()?,
            selection: reader.read_i8()?,
        }),
        // Magic-tree menus are encoded with command -34, but the legacy client
        // confirms their selections through command 22 instead of the generic
        // NPC-menu command. Java discards the first byte and always routes the
        // selection to Dau Than (NPC 4), so do not trust that byte as an NPC id.
        Command(22) => {
            let _ = reader.read_i8()?;
            Ok(ClientRequest::ConfirmNpcMenu {
                npc_id: MAGIC_TREE_NPC_ID.0,
                selection: reader.read_i8()?,
            })
        }
        Command(-34) => decode_magic_tree_request(&mut reader),
        Command(-81) => decode_combine_request(&mut reader),
        Command(6) => Ok(ClientRequest::BuyShopItem {
            purchase_type: reader.read_i8()?,
            template_id: reader.read_i16()?,
        }),
        Command(7) => Ok(ClientRequest::SellItem {
            action: reader.read_i8()?,
            container: reader.read_i8()?,
            slot: reader.read_i16()?,
        }),
        Command::ZONE_CHAT => Ok(ClientRequest::ZoneChat {
            text: reader.read_utf()?,
        }),
        Command::GLOBAL_CHAT_REQUEST => Ok(ClientRequest::GlobalChat {
            text: reader.read_utf()?,
        }),
        Command::PRIVATE_CHAT_REQUEST => Ok(ClientRequest::PrivateChat {
            player_id: reader.read_i32()?,
            text: reader.read_utf()?,
        }),
        Command::USE_ITEM => Ok(ClientRequest::TransferItem {
            transfer_type: reader.read_i8()?,
            slot: reader.read_i8()?,
        }),
        Command::ITEM_ACTION => decode_item_action(&mut reader),
        _ => Ok(ClientRequest::Unknown(message)),
    }
}

fn decode_unavailable_feature(
    reader: &mut MessageReader<'_>,
    feature: UnavailableClientFeature,
) -> ClientRequest {
    // Some of these payloads contain account credentials, gift codes, or
    // arbitrary user input. Consume them without parsing or retaining them.
    let _ = reader.read_remaining();
    ClientRequest::UnavailableFeature(feature)
}

fn decode_typed_input(reader: &mut MessageReader<'_>) -> Result<ClientRequest, ServiceError> {
    let field_count = usize::from(reader.read_u8()?);
    if !(1..=8).contains(&field_count) {
        return Err(ProtocolError::InvalidFrame("typed input field count is invalid").into());
    }
    let mut values = Vec::with_capacity(field_count);
    for _ in 0..field_count {
        let value = reader.read_utf()?;
        if value.chars().count() > 256 {
            return Err(ProtocolError::InvalidFrame("typed input field is too long").into());
        }
        values.push(value);
    }
    if reader.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("typed input has trailing payload").into());
    }
    Ok(ClientRequest::TypedInput(TypedInputSubmission { values }))
}

fn decode_trade_request(
    reader: &mut MessageReader<'_>,
    wide_economy: bool,
) -> Result<Option<TradeRequest>, ServiceError> {
    let action = reader.read_i8()?;
    let request = match action {
        0 => TradeRequest::Invite {
            player_id: reader.read_i32()?,
        },
        1 => TradeRequest::AcceptInvite {
            player_id: reader.read_i32()?,
        },
        2 => TradeRequest::AddOffer {
            slot: reader.read_i8()?,
            quantity: if wide_economy {
                reader.read_i64()?
            } else {
                i64::from(reader.read_i32()?)
            },
        },
        3 => TradeRequest::Cancel,
        5 => TradeRequest::Lock,
        7 => TradeRequest::Accept,
        _ => return Ok(None),
    };
    if reader.remaining() != 0 {
        return Err(ProtocolError::InvalidFrame("trade request has trailing payload").into());
    }
    Ok(Some(request))
}

fn decode_item_action(reader: &mut MessageReader<'_>) -> Result<ClientRequest, ServiceError> {
    let action = reader.read_i8()?;
    let container = reader.read_i8()?;
    let slot = reader.read_i8()?;
    let template_id = (action == 0 && slot == -1)
        .then(|| reader.read_i16())
        .transpose()?;
    Ok(ClientRequest::UseBagItem {
        action,
        container,
        slot,
        template_id,
    })
}

fn decode_magic_tree_request(
    reader: &mut MessageReader<'_>,
) -> Result<ClientRequest, ServiceError> {
    Ok(ClientRequest::MagicTree {
        action: reader.read_i8()?,
    })
}

fn decode_combine_request(reader: &mut MessageReader<'_>) -> Result<ClientRequest, ServiceError> {
    let action = reader.read_i8()?;
    if action == 10 {
        let target_stars = reader.read_u8()?;
        let count = reader.read_u8()?;
        if !(1..=2).contains(&count) || reader.remaining() != usize::from(count) * 3 {
            return Err(ProtocolError::InvalidFrame("invalid auto crystal selection").into());
        }
        let mut items = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            items.push((reader.read_i8()?, reader.read_i16()?));
        }
        return Ok(ClientRequest::AutoCrystalCombine { target_stars, items });
    }
    let count = reader.read_i8()?;
    let mut item_indices = Vec::with_capacity(usize::try_from(count.max(0)).unwrap_or_default());
    for _ in 0..count {
        item_indices.push(reader.read_i8()?);
    }
    Ok(ClientRequest::Combine {
        action,
        item_indices,
    })
}

fn decode_combat_flag_request(
    reader: &mut MessageReader<'_>,
) -> Result<Option<ClientRequest>, ServiceError> {
    match reader.read_i8()? {
        0 => Ok(Some(ClientRequest::OpenCombatFlagMenu)),
        1 => Ok(Some(ClientRequest::ChooseCombatFlag {
            flag: reader.read_i8()?,
        })),
        _ => Ok(None),
    }
}

fn decode_consignment_request(
    reader: &mut MessageReader<'_>,
    wide_economy: bool,
) -> Result<Option<ClientRequest>, ServiceError> {
    let action = reader.read_i8()?;
    let request = match action {
        0 => {
            let slot = reader.read_i16()?;
            let money_type = reader.read_i8()?;
            let price = if wide_economy {
                reader.read_i64()?
            } else {
                i64::from(reader.read_i32()?)
            };
            let quantity = if reader.remaining() >= 4 {
                i64::from(reader.read_i32()?)
            } else {
                i64::from(reader.read_i8()?)
            };
            ClientRequest::ConsignmentList {
                slot,
                money_type,
                price,
                quantity,
            }
        }
        1 | 2 => ClientRequest::ConsignmentClaim {
            action,
            listing_id: reader.read_i16()?,
        },
        3 => {
            let listing_id = reader.read_i16()?;
            if reader.remaining() >= 1 {
                let _ = reader.read_i8()?;
            }
            if reader.remaining() >= 4 {
                let _ = reader.read_i32()?;
            }
            ClientRequest::ConsignmentBuy { listing_id }
        }
        4 => ClientRequest::ConsignmentPage {
            tab: reader.read_i8()?,
            page: reader.read_i8()?,
        },
        5 => ClientRequest::ConsignmentBump {
            listing_id: reader.read_i16()?,
        },
        _ => return Ok(None),
    };
    Ok(Some(request))
}

fn decode_resource_request(
    reader: &mut MessageReader<'_>,
) -> Result<Option<ClientRequest>, ServiceError> {
    match reader.read_i8()? {
        0 => Ok(Some(ClientRequest::ResourceVersion)),
        1 => Ok(Some(ClientRequest::ResourceSize)),
        2 => Ok(Some(ClientRequest::ResourceData)),
        3 => Ok(Some(ClientRequest::ResourceDataComplete)),
        _ => Ok(None),
    }
}

fn decode_register_account(reader: &mut MessageReader<'_>) -> Result<ClientRequest, ServiceError> {
    let mut strings = Vec::new();
    while reader.remaining() > 0 {
        strings.push(reader.read_utf()?);
    }
    if strings.len() >= 2 {
        let password = strings.pop().unwrap();
        let username = strings.pop().unwrap();
        Ok(ClientRequest::RegisterAccount { username, password })
    } else {
        Err(ProtocolError::InvalidFrame("invalid register account payload").into())
    }
}

fn decode_login(reader: &mut MessageReader<'_>) -> Result<Option<ClientRequest>, ServiceError> {
    match reader.read_i8()? {
        0 => Ok(Some(ClientRequest::Login {
            username: reader.read_utf()?,
            password: reader.read_utf()?,
        })),
        2 => Ok(Some(ClientRequest::ClientProfile(ClientProfile {
            client_type: reader.read_i8()?,
            zoom_level: reader.read_i8()?,
            is_gprs: reader.read_bool()?,
            width: reader.read_i32()?,
            height: reader.read_i32()?,
            is_qwerty: reader.read_bool()?,
            is_touch: reader.read_bool()?,
            platform: reader.read_utf()?,
        }))),
        _ => Ok(None),
    }
}

fn decode_create_character(
    reader: &mut MessageReader<'_>,
) -> Result<Option<ClientRequest>, ServiceError> {
    match reader.read_i8()? {
        2 => Ok(Some(ClientRequest::CreateCharacter {
            name: reader.read_utf()?,
            gender: reader.read_i8()?,
            hair: reader.read_i8()?,
        })),
        6 => Ok(Some(ClientRequest::MapUpdate)),
        7 => Ok(Some(ClientRequest::SkillUpdate)),
        8 => Ok(Some(ClientRequest::ItemUpdate)),
        10 => Ok(Some(ClientRequest::MapTemplate {
            map_id: reader.read_u8()?,
        })),
        13 => Ok(Some(ClientRequest::ClientReady)),
        _ => Ok(None),
    }
}

fn decode_player_subcommand(
    reader: &mut MessageReader<'_>,
) -> Result<Option<ClientRequest>, ServiceError> {
    match reader.read_i8()? {
        16 => Ok(Some(ClientRequest::IncreasePoint {
            stat_type: reader.read_i8()?,
            point: reader.read_i16()?,
        })),
        18 => Ok(Some(ClientRequest::IncreasePetPoint {
            stat_type: reader.read_i8()?,
            point: reader.read_i16()?,
        })),
        17 => Ok(Some(ClientRequest::UpgradeSkill {
            skill_slot: reader.read_i8()?,
            quoted_cost: reader.read_i16()?,
        })),
        19 => Ok(Some(ClientRequest::UpgradePetSkill {
            skill_slot: reader.read_i8()?,
            quoted_cost: reader.read_i16()?,
        })),
        64 => Ok(Some(ClientRequest::PlayerSubMenu {
            player_id: reader.read_i32()?,
            menu_id: reader.read_i16()?,
        })),
        _ => Ok(None),
    }
}

fn decode_skill_shortcuts(reader: &mut MessageReader<'_>) -> Result<[i8; 10], ServiceError> {
    let mut values = [-1; 10];
    for value in &mut values {
        if reader.remaining() == 0 {
            break;
        }
        *value = reader.read_i8()?;
    }
    Ok(values)
}

#[derive(Debug)]
pub enum ServiceError {
    Protocol(ProtocolError),
    Persistence(nro_persistence::PersistenceError),
    Economy(nro_domain::EconomyError),
    Io(std::io::Error),
    Unauthorized,
    InvalidState(&'static str),
}

impl fmt::Display for ServiceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Protocol(error) => error.fmt(formatter),
            Self::Persistence(error) => error.fmt(formatter),
            Self::Economy(error) => error.fmt(formatter),
            Self::Io(error) => error.fmt(formatter),
            Self::Unauthorized => formatter.write_str("Bạn chưa đăng nhập"),
            Self::InvalidState(reason) => {
                write!(formatter, "Không thể thực hiện thao tác: {reason}")
            }
        }
    }
}

impl std::error::Error for ServiceError {}

impl From<ProtocolError> for ServiceError {
    fn from(error: ProtocolError) -> Self {
        Self::Protocol(error)
    }
}

impl From<nro_persistence::PersistenceError> for ServiceError {
    fn from(error: nro_persistence::PersistenceError) -> Self {
        Self::Persistence(error)
    }
}

impl From<nro_domain::EconomyError> for ServiceError {
    fn from(error: nro_domain::EconomyError) -> Self {
        Self::Economy(error)
    }
}

impl From<std::io::Error> for ServiceError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

#[cfg(test)]
mod quest_farm_regression_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use nro_protocol::MessageWriter;

    #[test]
    fn decodes_login_without_logging_secret() {
        let mut writer = MessageWriter::new();
        writer.write_i8(0);
        writer.write_utf("test").unwrap();
        writer.write_utf("1234").unwrap();
        assert_eq!(
            decode_request(writer.into_message(-29)).unwrap(),
            ClientRequest::Login {
                username: "test".to_owned(),
                password: "1234".to_owned(),
            }
        );
    }

    #[test]
    fn decodes_create_character_subcommand() {
        let mut writer = MessageWriter::new();
        writer.write_i8(2);
        writer.write_utf("TrầnCường").unwrap();
        writer.write_i8(2);
        writer.write_i8(6);
        assert_eq!(
            decode_request(writer.into_message(-28)).unwrap(),
            ClientRequest::CreateCharacter {
                name: "TrầnCường".to_owned(),
                gender: 2,
                hair: 6,
            }
        );
    }

    #[test]
    fn decodes_unavailable_features_without_retaining_sensitive_payloads() {
        let cases = [
            (-76, UnavailableClientFeature::Achievement),
            (-118, UnavailableClientFeature::SuperRank),
        ];

        for (command, feature) in cases {
            let sensitive = format!("credential-or-code-for-command-{command}-943857");
            let request =
                decode_request(Message::new(command, sensitive.as_bytes().to_vec())).unwrap();

            assert_eq!(request, ClientRequest::UnavailableFeature(feature));
            let debug = format!("{request:?}");
            assert_eq!(debug, format!("UnavailableFeature({feature:?})"));
            assert!(!debug.contains(&sensitive));
        }
    }

    #[test]
    fn decodes_typed_input_without_exposing_values_in_debug_output() {
        let mut writer = MessageWriter::new();
        writer.write_u8(1);
        writer.write_utf("SECRET_GIFTCODE_2026").unwrap();
        let request = decode_request(writer.into_message(-125)).unwrap();
        let ClientRequest::TypedInput(submission) = &request else {
            panic!("typed input request expected");
        };
        assert_eq!(submission.values(), ["SECRET_GIFTCODE_2026"]);
        let debug = format!("{request:?}");
        assert_eq!(debug, "TypedInput(TypedInputSubmission { field_count: 1 })");
        assert!(!debug.contains("SECRET_GIFTCODE_2026"));
    }

    #[test]
    fn rejects_malformed_typed_input() {
        assert!(decode_request(Message::new(-125, vec![0])).is_err());

        let mut trailing = MessageWriter::new();
        trailing.write_u8(1);
        trailing.write_utf("CODE").unwrap();
        trailing.write_u8(99);
        assert!(decode_request(trailing.into_message(-125)).is_err());
    }

    #[test]
    fn decodes_skill_upgrade_subcommands() {
        let mut player = MessageWriter::new();
        player.write_i8(17);
        player.write_i8(2);
        player.write_i16(500);
        assert_eq!(
            decode_request(player.into_message(-30)).unwrap(),
            ClientRequest::UpgradeSkill {
                skill_slot: 2,
                quoted_cost: 500,
            }
        );

        let mut pet = MessageWriter::new();
        pet.write_i8(19);
        pet.write_i8(1);
        pet.write_i16(1_000);
        assert_eq!(
            decode_request(pet.into_message(-30)).unwrap(),
            ClientRequest::UpgradePetSkill {
                skill_slot: 1,
                quoted_cost: 1_000,
            }
        );
    }

    #[test]
    fn decodes_trade_and_clan_donation_requests_strictly() {
        let mut invite = MessageWriter::new();
        invite.write_i8(0);
        invite.write_i32(42);
        assert_eq!(
            decode_request(invite.into_message(-86)).unwrap(),
            ClientRequest::Trade(TradeRequest::Invite { player_id: 42 })
        );

        let mut offered_item = MessageWriter::new();
        offered_item.write_i8(2);
        offered_item.write_i8(3);
        offered_item.write_i32(99);
        assert_eq!(
            decode_request(offered_item.into_message(-86)).unwrap(),
            ClientRequest::Trade(TradeRequest::AddOffer {
                slot: 3,
                quantity: 99,
            })
        );
        assert_eq!(
            decode_request(Message::new(-86, vec![5])).unwrap(),
            ClientRequest::Trade(TradeRequest::Lock)
        );

        let mut donation = MessageWriter::new();
        donation.write_i32(7);
        assert_eq!(
            decode_request(donation.into_message(-54)).unwrap(),
            ClientRequest::ClanDonate { message_id: 7 }
        );
        assert_eq!(
            decode_request(Message::new(-51, vec![1])).unwrap(),
            ClientRequest::ClanAskForPea
        );

        assert!(decode_request(Message::new(-86, vec![5, 0])).is_err());
        assert!(decode_request(Message::new(-54, vec![0, 0, 0, 1, 0])).is_err());
        assert!(decode_request(Message::new(-51, vec![1, 0])).is_err());
    }

    #[test]
    fn decodes_strict_friend_and_enemy_actions() {
        assert_eq!(
            decode_request(Message::new(FRIEND_COMMAND, vec![0])).unwrap(),
            ClientRequest::Friend(FriendRequest::OpenList)
        );
        let mut friend_add = MessageWriter::new();
        friend_add.write_i8(1);
        friend_add.write_i32(42);
        assert_eq!(
            decode_request(friend_add.into_message(FRIEND_COMMAND)).unwrap(),
            ClientRequest::Friend(FriendRequest::MakeFriend {
                target_id: nro_domain::PlayerId(42),
            })
        );
        let mut friend_remove = MessageWriter::new();
        friend_remove.write_i8(2);
        friend_remove.write_i32(43);
        assert_eq!(
            decode_request(friend_remove.into_message(FRIEND_COMMAND)).unwrap(),
            ClientRequest::Friend(FriendRequest::RemoveFriend {
                target_id: nro_domain::PlayerId(43),
            })
        );

        assert_eq!(
            decode_request(Message::new(ENEMY_COMMAND, vec![0])).unwrap(),
            ClientRequest::Enemy(EnemyRequest::OpenList)
        );
        let mut revenge = MessageWriter::new();
        revenge.write_i8(1);
        revenge.write_i32(44);
        assert_eq!(
            decode_request(revenge.into_message(ENEMY_COMMAND)).unwrap(),
            ClientRequest::Enemy(EnemyRequest::Revenge {
                target_id: nro_domain::PlayerId(44),
            })
        );
        let mut enemy_remove = MessageWriter::new();
        enemy_remove.write_i8(2);
        enemy_remove.write_i32(45);
        assert_eq!(
            decode_request(enemy_remove.into_message(ENEMY_COMMAND)).unwrap(),
            ClientRequest::Enemy(EnemyRequest::RemoveEnemy {
                target_id: nro_domain::PlayerId(45),
            })
        );
    }

    #[test]
    fn rejects_malformed_known_social_actions_without_guessing() {
        assert!(matches!(
            decode_request(Message::new(FRIEND_COMMAND, vec![1, 0, 0, 0])),
            Err(ServiceError::Protocol(ProtocolError::UnexpectedEof { .. }))
        ));
        assert!(matches!(
            decode_request(Message::new(ENEMY_COMMAND, vec![0, 7])),
            Err(ServiceError::Protocol(ProtocolError::InvalidFrame(
                "enemy request has trailing payload"
            )))
        ));

        let unknown = Message::new(FRIEND_COMMAND, vec![9, 1, 2, 3]);
        assert_eq!(
            decode_request(unknown.clone()).unwrap(),
            ClientRequest::Unknown(unknown)
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn decodes_client_profile_and_static_asset_requests() {
        let mut writer = MessageWriter::new();
        writer.write_i8(2);
        writer.write_i8(4);
        writer.write_i8(2);
        writer.write_bool(false);
        writer.write_i32(1920);
        writer.write_i32(1080);
        writer.write_bool(true);
        writer.write_bool(false);
        writer.write_utf("PC|2.3.1").unwrap();
        let ClientRequest::ClientProfile(profile) =
            decode_request(writer.into_message(-29)).unwrap()
        else {
            panic!("expected client profile");
        };
        assert_eq!(profile.version_code(), 231);
        assert_eq!(profile.asset_zoom_level(), 2);

        assert_eq!(
            decode_request(Message::new(-87, Vec::new())).unwrap(),
            ClientRequest::DataUpdate
        );
        assert_eq!(
            decode_request(Message::new(-28, vec![10, 39])).unwrap(),
            ClientRequest::MapTemplate { map_id: 39 }
        );
        assert_eq!(
            decode_request(Message::new(11, vec![7])).unwrap(),
            ClientRequest::MobTemplate { mob_id: 7 }
        );
        assert_eq!(
            decode_request(Message::new(-41, vec![2])).unwrap(),
            ClientRequest::Captions { gender: 2 }
        );
        assert_eq!(
            decode_request(Message::new(-74, vec![1])).unwrap(),
            ClientRequest::ResourceSize
        );
        assert_eq!(
            decode_request(Message::new(-74, vec![0])).unwrap(),
            ClientRequest::ResourceVersion
        );
        assert_eq!(
            decode_request(Message::new(-74, vec![1])).unwrap(),
            ClientRequest::ResourceSize
        );
        assert_eq!(
            decode_request(Message::new(-74, vec![2])).unwrap(),
            ClientRequest::ResourceData
        );
        assert_eq!(
            decode_request(Message::new(-74, vec![3])).unwrap(),
            ClientRequest::ResourceDataComplete
        );
        assert_eq!(
            decode_request(Message::new(-101, Vec::new())).unwrap(),
            ClientRequest::Login2
        );
        let mut reg_msg = MessageWriter::new();
        for _ in 0..7 {
            reg_msg.write_utf("dummy").unwrap();
        }
        reg_msg.write_utf("myuser").unwrap();
        reg_msg.write_utf("mypass123").unwrap();
        assert_eq!(
            decode_request(reg_msg.into_message(42)).unwrap(),
            ClientRequest::RegisterAccount {
                username: "myuser".to_owned(),
                password: "mypass123".to_owned(),
            }
        );
        assert_eq!(
            decode_request(Message::new(-67, 7_i32.to_be_bytes().to_vec())).unwrap(),
            ClientRequest::IconTemplate { id: 7 }
        );
        let mut image = MessageWriter::new();
        image.write_utf("aura_0_0").unwrap();
        assert_eq!(
            decode_request(image.into_message(66)).unwrap(),
            ClientRequest::ImageByName {
                name: "aura_0_0".to_owned()
            }
        );
        assert_eq!(
            decode_request(Message::new(-66, 3_i16.to_be_bytes().to_vec())).unwrap(),
            ClientRequest::EffectTemplate { id: 3 }
        );
        assert_eq!(
            decode_request(Message::new(-32, 4_i16.to_be_bytes().to_vec())).unwrap(),
            ClientRequest::ItemBackgroundTemplate { id: 4 }
        );
        assert_eq!(
            decode_request(Message::new(112, Vec::new())).unwrap(),
            ClientRequest::OpenIntrinsicMenu
        );
        assert_eq!(
            decode_request(Message::new(-107, Vec::new())).unwrap(),
            ClientRequest::PetInfo
        );
        assert_eq!(
            decode_request(Message::new(-108, vec![2])).unwrap(),
            ClientRequest::PetStatus { status: 2 }
        );
        assert_eq!(
            decode_request(Message::new(-103, vec![0])).unwrap(),
            ClientRequest::OpenCombatFlagMenu
        );
        assert_eq!(
            decode_request(Message::new(-103, vec![1, 8])).unwrap(),
            ClientRequest::ChooseCombatFlag { flag: 8 }
        );
        assert_eq!(
            decode_request(Message::new(-104, 123_456_i32.to_be_bytes().to_vec())).unwrap(),
            ClientRequest::ManageAccountProtection
        );
        let mut malformed_protection = 123_456_i32.to_be_bytes().to_vec();
        malformed_protection.push(0);
        assert!(decode_request(Message::new(-104, malformed_protection)).is_err());
        let mut consign = MessageWriter::new();
        consign.write_i8(0);
        consign.write_i16(3);
        consign.write_i8(1);
        consign.write_i32(25_000);
        consign.write_i32(7);
        assert_eq!(
            decode_request(consign.into_message(-100)).unwrap(),
            ClientRequest::ConsignmentList {
                slot: 3,
                money_type: 1,
                price: 25_000,
                quantity: 7,
            }
        );
        assert_eq!(
            decode_request(Message::new(-100, vec![4, 2, 3])).unwrap(),
            ClientRequest::ConsignmentPage { tab: 2, page: 3 }
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn decodes_combat_targets_and_skill_selection() {
        assert_eq!(
            decode_request(Message::new(-30, vec![16, 2, 0, 5])).unwrap(),
            ClientRequest::IncreasePoint {
                stat_type: 2,
                point: 5,
            }
        );
        assert_eq!(
            decode_request(Message::new(-30, vec![18, 3, 0, 7])).unwrap(),
            ClientRequest::IncreasePetPoint {
                stat_type: 3,
                point: 7,
            }
        );
        assert!(decode_request(Message::new(-30, vec![18, 3, 0])).is_err());

        let mut clan_search = MessageWriter::new();
        clan_search.write_utf("").unwrap();
        assert_eq!(
            decode_request(clan_search.into_message(-47)).unwrap(),
            ClientRequest::ClanList {
                search: String::new(),
            }
        );

        let mut clan_decision = MessageWriter::new();
        clan_decision.write_i32(1234);
        clan_decision.write_i8(0);
        assert_eq!(
            decode_request(clan_decision.into_message(-49)).unwrap(),
            ClientRequest::ClanJoinDecision {
                message_id: 1234,
                action: 0,
            }
        );
        assert!(decode_request(Message::new(-49, 1234_i32.to_be_bytes().to_vec())).is_err());
        assert!(decode_request(Message::new(-49, vec![0, 0, 4, 210, 1, 99])).is_err());

        let mut player_menu = MessageWriter::new();
        player_menu.write_i32(1234);
        assert_eq!(
            decode_request(player_menu.into_message(-79)).unwrap(),
            ClientRequest::PlayerMenu { player_id: 1234 }
        );

        let mut player_submenu = MessageWriter::new();
        player_submenu.write_i8(64);
        player_submenu.write_i32(1234);
        player_submenu.write_i16(504);
        assert_eq!(
            decode_request(player_submenu.into_message(-30)).unwrap(),
            ClientRequest::PlayerSubMenu {
                player_id: 1234,
                menu_id: 504,
            }
        );

        let mut writer = MessageWriter::new();
        writer.write_i8(7);
        assert_eq!(
            decode_request(writer.into_message(54)).unwrap(),
            ClientRequest::AttackMob {
                mob_index: 7,
                master_id: None,
            }
        );

        let mut writer = MessageWriter::new();
        writer.write_i8(-1);
        writer.write_i32(1234);
        assert_eq!(
            decode_request(writer.into_message(54)).unwrap(),
            ClientRequest::AttackMob {
                mob_index: -1,
                master_id: Some(1234),
            }
        );

        let mut writer = MessageWriter::new();
        writer.write_i32(1234);
        assert_eq!(
            decode_request(writer.into_message(-60)).unwrap(),
            ClientRequest::AttackPlayer { player_id: 1234 }
        );

        let mut writer = MessageWriter::new();
        writer.write_i16(4);
        assert_eq!(
            decode_request(writer.into_message(34)).unwrap(),
            ClientRequest::SelectSkill { template_id: 4 }
        );

        assert_eq!(
            decode_request(Message::new(29, Vec::new())).unwrap(),
            ClientRequest::OpenZoneList
        );
        assert_eq!(
            decode_request(Message::new(-91, vec![3])).unwrap(),
            ClientRequest::ChooseCapsuleMap { index: 3 }
        );
        assert_eq!(
            decode_request(Message::new(-23, Vec::new())).unwrap(),
            ClientRequest::ChangeMapWaypoint
        );
        assert_eq!(
            decode_request(Message::new(-33, Vec::new())).unwrap(),
            ClientRequest::ChangeMapWaypoint
        );
        assert_eq!(
            decode_request(Message::new(-16, Vec::new())).unwrap(),
            ClientRequest::Revive
        );
        assert_eq!(
            decode_request(Message::new(-15, Vec::new())).unwrap(),
            ClientRequest::ReturnHome
        );
        assert_eq!(
            decode_request(Message::new(-105, Vec::new())).unwrap(),
            ClientRequest::CompleteTransport
        );
        assert_eq!(
            decode_request(Message::new(-113, vec![0, 1, 2])).unwrap(),
            ClientRequest::SkillShortcuts {
                values: [0, 1, 2, -1, -1, -1, -1, -1, -1, -1]
            }
        );
        assert_eq!(
            decode_request(Message::new(-20, vec![0, 7])).unwrap(),
            ClientRequest::PickMapItem { item_id: 7 }
        );

        let mut writer = MessageWriter::new();
        writer.write_i16(11);
        assert_eq!(
            decode_request(writer.into_message(33)).unwrap(),
            ClientRequest::OpenNpcMenu { npc_id: 11 }
        );

        let mut writer = MessageWriter::new();
        writer.write_i16(11);
        writer.write_i8(2);
        assert_eq!(
            decode_request(writer.into_message(32)).unwrap(),
            ClientRequest::ConfirmNpcMenu {
                npc_id: 11,
                selection: 2,
            }
        );

        // The first byte in command 22 is legacy framing, not a caller-selected
        // NPC. Routing it to the fixed magic-tree NPC lets the runtime reuse its
        // pending-menu validation instead of trusting client-controlled context.
        assert_eq!(
            decode_request(Message::new(22, vec![99, 2])).unwrap(),
            ClientRequest::ConfirmNpcMenu {
                npc_id: MAGIC_TREE_NPC_ID.0,
                selection: 2,
            }
        );
        assert!(decode_request(Message::new(22, vec![4])).is_err());

        assert_eq!(
            decode_request(Message::new(-34, vec![2])).unwrap(),
            ClientRequest::MagicTree { action: 2 }
        );

        let mut writer = MessageWriter::new();
        writer.write_utf("hello zone").unwrap();
        assert_eq!(
            decode_request(writer.into_message(44)).unwrap(),
            ClientRequest::ZoneChat {
                text: "hello zone".to_owned(),
            }
        );

        let mut writer = MessageWriter::new();
        writer.write_utf("hello world").unwrap();
        assert_eq!(
            decode_request(writer.into_message(-71)).unwrap(),
            ClientRequest::GlobalChat {
                text: "hello world".to_owned(),
            }
        );

        let mut writer = MessageWriter::new();
        writer.write_i32(1234);
        writer.write_utf("hello private").unwrap();
        assert_eq!(
            decode_request(writer.into_message(-72)).unwrap(),
            ClientRequest::PrivateChat {
                player_id: 1234,
                text: "hello private".to_owned(),
            }
        );

        assert_eq!(
            decode_request(Message::new(-40, vec![4, 7])).unwrap(),
            ClientRequest::TransferItem {
                transfer_type: 4,
                slot: 7,
            }
        );
    }

    #[test]
    fn owned_mob_attack_requires_master_id() {
        assert!(decode_request(Message::new(54, vec![u8::MAX])).is_err());
    }

    #[test]
    fn decodes_item_actions_by_slot_and_template() {
        assert_eq!(
            decode_request(Message::new(-43, vec![0, 1, 7])).unwrap(),
            ClientRequest::UseBagItem {
                action: 0,
                container: 1,
                slot: 7,
                template_id: None,
            }
        );

        let mut writer = MessageWriter::new();
        writer.write_i8(0);
        writer.write_i8(1);
        writer.write_i8(-1);
        writer.write_i16(13);
        assert_eq!(
            decode_request(writer.into_message(-43)).unwrap(),
            ClientRequest::UseBagItem {
                action: 0,
                container: 1,
                slot: -1,
                template_id: Some(13),
            }
        );

        let mut writer = MessageWriter::new();
        writer.write_i8(0);
        writer.write_i16(194);
        assert_eq!(
            decode_request(writer.into_message(6)).unwrap(),
            ClientRequest::BuyShopItem {
                purchase_type: 0,
                template_id: 194,
            }
        );

        let mut writer = MessageWriter::new();
        writer.write_i8(1);
        writer.write_i8(1);
        writer.write_i16(3);
        assert_eq!(
            decode_request(writer.into_message(7)).unwrap(),
            ClientRequest::SellItem {
                action: 1,
                container: 1,
                slot: 3,
            }
        );
    }
}
