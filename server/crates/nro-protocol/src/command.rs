#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameLength {
    Standard16,
    Extended24,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Command(pub i8);

impl Command {
    pub const HANDSHAKE: Self = Self(-27);
    pub const LOGIN: Self = Self(-29);
    pub const LOGIN_2: Self = Self(-101);
    pub const CREATE_CHARACTER: Self = Self(-28);
    pub const FINISH_UPDATE: Self = Self(-38);
    pub const FINISH_LOAD_MAP: Self = Self(-39);
    pub const CHANGE_MAP: Self = Self(-23);
    pub const CHANGE_ZONE: Self = Self(21);
    pub const MOVE: Self = Self(-7);
    pub const ATTACK_MOB: Self = Self(54);
    pub const ATTACK_PLAYER: Self = Self(-60);
    pub const SELECT_SKILL: Self = Self(34);
    pub const USE_ITEM: Self = Self(-40);
    pub const ITEM_ACTION: Self = Self(-43);
    pub const CAPTION: Self = Self(-41);
    pub const CONFIRM_NPC_MENU: Self = Self(32);
    pub const OPEN_NPC_MENU: Self = Self(33);
    pub const ZONE_CHAT: Self = Self(44);
    pub const GLOBAL_CHAT_REQUEST: Self = Self(-71);
    pub const PRIVATE_CHAT_REQUEST: Self = Self(-72);
    pub const GLOBAL_CHAT_MESSAGE: Self = Self(92);
    pub const PET_INFO: Self = Self(-107);
    pub const PET_STATUS: Self = Self(-108);
    pub const BOSS_RADAR: Self = Self(-116);
    pub const RETURN_HOME: Self = Self(-15);

    #[must_use]
    pub const fn server_frame_length(self) -> FrameLength {
        match self.0 {
            -32 | -66 | -74 | 11 | -67 | -87 | -116 | 66 => FrameLength::Extended24,
            _ => FrameLength::Standard16,
        }
    }
}

impl From<i8> for Command {
    fn from(value: i8) -> Self {
        Self(value)
    }
}
