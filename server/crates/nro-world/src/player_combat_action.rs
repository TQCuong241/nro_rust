use crate::combat_observation::CombatObservationScopeSource;
use crate::{
    ActorIdentity, PlayerId, PlayerPublicationAuthorization, SkillTemplateId, WorldCommand,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayerSkillUseCommit {
    pub(crate) sequence: u64,
    pub template_id: SkillTemplateId,
    pub learned_clock_updated: bool,
    pub used_at_ms: u64,
}

#[derive(Clone, Debug)]
pub struct PlayerCombatAuthorization(Arc<CombatAuthorizationRecord>);

#[derive(Debug)]
struct CombatAuthorizationRecord {
    source: PlayerPublicationAuthorization,
    scope_source: CombatObservationScopeSource,
    scope: Option<ActorIdentity>,
}

impl PartialEq for PlayerCombatAuthorization {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PlayerCombatAuthorization {}

impl PlayerCombatAuthorization {
    pub(crate) fn issue(
        source: PlayerPublicationAuthorization,
        scope_source: CombatObservationScopeSource,
    ) -> Option<Self> {
        let scope = scope_source.snapshot();
        source.is_current().then(|| {
            Self(Arc::new(CombatAuthorizationRecord {
                source,
                scope_source,
                scope,
            }))
        })
    }

    #[must_use]
    pub fn source_authorization(&self) -> &PlayerPublicationAuthorization {
        &self.0.source
    }

    #[must_use]
    pub fn authorize(&self, command: WorldCommand) -> Option<PlayerCombatAction> {
        (command_player(&command) == Some(self.0.source.source_owner().0)).then(|| {
            PlayerCombatAction(Arc::new(CombatActionRecord {
                authorization: self.clone(),
                command,
                used: Mutex::new(false),
                skill_use: Mutex::new(None),
            }))
        })
    }

    pub fn publish_if_current<ResultValue>(
        &self,
        publish: impl FnOnce() -> ResultValue,
    ) -> Option<ResultValue> {
        self.0
            .scope_source
            .with_current(self.0.scope.as_ref(), || {
                PlayerPublicationAuthorization::publish_if_current(
                    std::slice::from_ref(&self.0.source),
                    publish,
                )
            })
            .flatten()
    }
}

#[derive(Clone, Debug)]
pub struct PlayerCombatAction(Arc<CombatActionRecord>);

#[derive(Debug)]
struct CombatActionRecord {
    authorization: PlayerCombatAuthorization,
    command: WorldCommand,
    used: Mutex<bool>,
    skill_use: Mutex<Option<PlayerSkillUseCommit>>,
}

impl PartialEq for PlayerCombatAction {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PlayerCombatAction {}

impl PlayerCombatAction {
    #[must_use]
    pub fn source_authorization(&self) -> &PlayerPublicationAuthorization {
        self.0.authorization.source_authorization()
    }

    #[must_use]
    pub fn committed_skill_use(&self) -> Option<PlayerSkillUseCommit> {
        *self.0.skill_use.lock().expect("skill use commit poisoned")
    }

    pub fn publish_if_current<ResultValue>(
        &self,
        publish: impl FnOnce() -> ResultValue,
    ) -> Option<ResultValue> {
        self.0.authorization.publish_if_current(publish)
    }

    pub fn publish_with_recipients<ResultValue>(
        &self,
        recipients: &[PlayerPublicationAuthorization],
        publish: impl FnOnce() -> ResultValue,
    ) -> Option<ResultValue> {
        let authorization = &self.0.authorization.0;
        let mut guards = vec![authorization.source.clone()];
        guards.extend_from_slice(recipients);
        authorization
            .scope_source
            .with_current(authorization.scope.as_ref(), || {
                PlayerPublicationAuthorization::publish_if_current(&guards, publish)
            })
            .flatten()
    }

    pub(crate) fn record_skill_use(&self, committed: PlayerSkillUseCommit) {
        *self.0.skill_use.lock().expect("skill use commit poisoned") = Some(committed);
    }

    #[must_use]
    pub fn skill_template(&self) -> Option<SkillTemplateId> {
        self.non_focus_skill().map(|(template, _)| template)
    }

    #[must_use]
    pub fn non_focus_skill(&self) -> Option<(SkillTemplateId, i8)> {
        match &self.0.command {
            WorldCommand::ExecuteSkillNotFocus {
                template_id, status, ..
            } => Some((*template_id, *status)),
            _ => None,
        }
    }

    pub(crate) fn attacker_id(&self) -> Option<PlayerId> {
        (!matches!(self.0.command, WorldCommand::SelectSkill { .. }))
            .then(|| self.source_authorization().source_owner().0)
    }

    pub(crate) fn execute_if_current<ResultValue>(
        &self,
        scope_source: &CombatObservationScopeSource,
        execute: impl FnOnce(WorldCommand) -> ResultValue,
    ) -> Option<ResultValue> {
        let authorization = &self.0.authorization.0;
        if authorization.scope_source != *scope_source {
            return None;
        }
        let mut used = self.0.used.lock().expect("combat action receipt poisoned");
        if *used {
            return None;
        }
        self.0.authorization.publish_if_current(|| {
            *used = true;
            execute(self.0.command.clone())
        })
    }
}

fn command_player(command: &WorldCommand) -> Option<PlayerId> {
    match command {
        WorldCommand::AttackMob { player_id, .. }
        | WorldCommand::AttackMobWithState { player_id, .. }
        | WorldCommand::ExecuteSkillNotFocus { player_id, .. }
        | WorldCommand::SelectSkill { player_id, .. } => Some(*player_id),
        WorldCommand::AttackPlayer { attacker_id, .. }
        | WorldCommand::AttackPlayerWithState { attacker_id, .. } => Some(*attacker_id),
        _ => None,
    }
}
