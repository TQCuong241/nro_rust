use super::{ActivePlayerSession, RuntimeHandler, SessionRegistry, SessionState};
use nro_domain::PlayerId;
use nro_protocol::Message;
use nro_world::{
    ActorIdentity, PlayerPublicationAuthorization, WorldCommand, WorldError, WorldResponse, ZoneKey,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SessionPlayerOwner {
    pub(crate) player_id: PlayerId,
    pub(crate) session_id: u64,
    identity: ActorIdentity,
}

impl SessionPlayerOwner {
    pub(super) fn from_authorization(authorization: &PlayerPublicationAuthorization) -> Self {
        let (player_id, session_id, identity) = authorization.source_owner();
        Self {
            player_id,
            session_id,
            identity,
        }
    }

    pub(crate) fn from_active(active: &ActivePlayerSession) -> Option<Self> {
        let (player_id, session_id, identity) = active
            .player_publication
            .actor
            .as_ref()?
            .publication
            .as_ref()?
            .source_owner();
        (active.session_id == session_id).then_some(Self {
            player_id,
            session_id,
            identity,
        })
    }

    pub(crate) fn matches(&self, active: &ActivePlayerSession) -> bool {
        active.id == self.player_id
            && active.session_id == self.session_id
            && Self::from_active(active).as_ref() == Some(self)
    }
}

impl SessionRegistry {
    pub(super) fn owner_for_session(&self, session_id: u64) -> Option<SessionPlayerOwner> {
        let SessionState::Active(active) = self.get(&session_id)? else {
            return None;
        };
        let owner = SessionPlayerOwner::from_active(active)?;
        (owner.session_id == session_id && owner.matches(active)).then_some(owner)
    }

    pub(super) fn current_owner_for_session(&self, session_id: u64) -> Option<SessionPlayerOwner> {
        let owner = self.owner_for_session(session_id)?;
        let SessionState::Active(active) = self.get(&session_id)? else {
            return None;
        };
        let authorization = active
            .player_publication
            .actor
            .as_ref()?
            .publication
            .as_ref()?;
        (self.session_for_player(owner.player_id) == Some(session_id)
            && authorization.is_current()
            && authorization.latest_presence().zone
                == Some(ZoneKey {
                    map_id: active.map_id,
                    zone_id: active.zone_id,
                }))
        .then_some(owner)
    }
}

impl RuntimeHandler {
    pub(crate) fn execute_player_action(
        &self,
        owner: &SessionPlayerOwner,
        command: WorldCommand,
    ) -> Result<WorldResponse, WorldError> {
        let authorization = {
            let sessions = self.sessions.lock().expect("session state poisoned");
            if sessions
                .current_owner_for_session(owner.session_id)
                .as_ref()
                != Some(owner)
            {
                return Err(WorldError::PlayerNotFound);
            }
            let Some(SessionState::Active(active)) = sessions.get(&owner.session_id) else {
                return Err(WorldError::PlayerNotFound);
            };
            active
                .player_publication
                .actor
                .as_ref()
                .and_then(|actor| actor.publication.clone())
                .ok_or(WorldError::PlayerNotFound)?
        };
        self.world.execute(WorldCommand::PlayerAction {
            authorization,
            command: Box::new(command),
        })
    }

    pub(super) fn mabu_progress_for_session(
        &self,
        session_id: u64,
    ) -> Option<super::MabuPlayerRuntime> {
        let scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        let sessions = self.sessions.lock().expect("session state poisoned");
        let owner = sessions.current_owner_for_session(session_id)?;
        scheduled
            .mabu
            .players
            .get(&owner.player_id)
            .filter(|state| state.owner == owner)
            .cloned()
    }

    pub(crate) fn send_current_owner_messages(
        &self,
        owner: &SessionPlayerOwner,
        messages: Vec<Message>,
        rejected_event: &'static str,
    ) {
        self.send_current_owner_messages_impl(owner, messages, rejected_event, None, || {});
    }

    pub(super) fn send_current_owner_messages_with_observation(
        &self,
        owner: &SessionPlayerOwner,
        messages: Vec<Message>,
        rejected_event: &'static str,
        observation: &nro_world::PlayerCombatObservation,
        before_publish: impl FnOnce(),
    ) {
        self.send_current_owner_messages_impl(
            owner,
            messages,
            rejected_event,
            Some(observation),
            before_publish,
        );
    }

    fn send_current_owner_messages_impl(
        &self,
        owner: &SessionPlayerOwner,
        messages: Vec<Message>,
        rejected_event: &'static str,
        observation: Option<&nro_world::PlayerCombatObservation>,
        before_publish: impl FnOnce(),
    ) {
        let sessions = self.sessions.lock().expect("session state poisoned");
        if sessions
            .current_owner_for_session(owner.session_id)
            .as_ref()
            != Some(owner)
        {
            return;
        }
        let Some(SessionState::Active(active)) = sessions.get(&owner.session_id) else {
            return;
        };
        let Some(authorization) = active
            .player_publication
            .actor
            .as_ref()
            .and_then(|actor| actor.publication.as_ref())
        else {
            return;
        };
        let publish = || {
            before_publish();
            self.send_session_messages(owner.session_id, messages, rejected_event);
        };
        if let Some(observation) = observation {
            observation.publish_if_current(std::slice::from_ref(authorization), publish);
        } else {
            PlayerPublicationAuthorization::publish_if_current(
                std::slice::from_ref(authorization),
                publish,
            );
        }
    }

    pub(super) fn current_owner_reply_with_observation(
        &self,
        owner: &SessionPlayerOwner,
        messages: Vec<Message>,
        observation: &nro_world::PlayerCombatObservation,
        before_publish: impl FnOnce(),
    ) -> Vec<Message> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        if sessions
            .current_owner_for_session(owner.session_id)
            .as_ref()
            != Some(owner)
        {
            return Vec::new();
        }
        let Some(SessionState::Active(active)) = sessions.get(&owner.session_id) else {
            return Vec::new();
        };
        let Some(authorization) = active
            .player_publication
            .actor
            .as_ref()
            .and_then(|actor| actor.publication.as_ref())
        else {
            return Vec::new();
        };
        observation
            .publish_if_current(std::slice::from_ref(authorization), || {
                before_publish();
                messages
            })
            .unwrap_or_default()
    }

    pub(crate) fn current_owner_reply(
        &self,
        owner: &SessionPlayerOwner,
        messages: Vec<Message>,
    ) -> Vec<Message> {
        let sessions = self.sessions.lock().expect("session state poisoned");
        if sessions
            .current_owner_for_session(owner.session_id)
            .as_ref()
            == Some(owner)
        {
            messages
        } else {
            Vec::new()
        }
    }

    pub(crate) fn send_owner_messages(
        &self,
        owner: &SessionPlayerOwner,
        messages: Vec<Message>,
        rejected_event: &'static str,
    ) {
        let sessions = self.sessions.lock().expect("session state poisoned");
        if sessions.owner_for_session(owner.session_id).as_ref() != Some(owner) {
            return;
        }
        self.send_session_messages(owner.session_id, messages, rejected_event);
    }

    pub(crate) fn remove_mabu_for_owner(&self, owner: &SessionPlayerOwner) {
        let mut scheduled = self
            .scheduled
            .lock()
            .expect("scheduled runtime state poisoned");
        if scheduled
            .mabu
            .players
            .get(&owner.player_id)
            .is_some_and(|state| state.owner == *owner)
        {
            scheduled.mabu.players.remove(&owner.player_id);
            scheduled
                .mabu
                .descend_menus
                .retain(|_, menu| menu.owner != *owner);
        }
    }
}
