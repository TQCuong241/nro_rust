use nro_services::{FragmentSlot, MagicTreeMenu};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntrinsicMenu {
    Base,
    CoreSelect,
    FragmentSelect,
    FragmentActions { slot: FragmentSlot },
    ConfirmFragmentReroll { slot: FragmentSlot },
    ConfirmGold,
    ConfirmVip,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConsignmentMenu {
    Base,
    Shop,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MabuEggMenu {
    Incubating,
    Ready,
    ConfirmHatch,
    ConfirmDestroy,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BaHatMitMenu {
    Base,
    PhaLe,
    PhaLeHoaMethod,
    NangCapTrangBi,
    CharmShop,
    BookMenu,
    StartCombine { slot: usize },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoiBanhRecipe {
    BanhTet,
    BanhChung,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoiBanhMenu {
    Base,
    ChooseRecipe,
    Confirm(NoiBanhRecipe),
    Dismiss,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TapionMenu {
    Base,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HomeElderMenu {
    Base,
    Talk,
    ConfirmDissolveClan,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GenderShopNpc {
    Bulma,
    Dende,
    Appule,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenNpcMenuContext {
    Registry(u8),
    MabuEgg(MabuEggMenu),
    MagicTree(MagicTreeMenu),
    Intrinsic(IntrinsicMenu),
    BaHatMit(BaHatMitMenu),
    NoiBanh(NoiBanhMenu),
    Tapion(TapionMenu),
    NgoKhong,
    SantaBase,
    SantaCheckin,
    SideTaskMenu,
    SideTaskDifficulty,
    MinigameKeoBuaBaoStake,
    MinigameKeoBuaBaoHand { stake: i64 },
    QuyLaoDoiPhieu,
    Shop(i16),
    Consignment(ConsignmentMenu),
    HomeElder(HomeElderMenu),
    GenderShop(GenderShopNpc),
    ConfirmGold,
    ConfirmVip,
}
