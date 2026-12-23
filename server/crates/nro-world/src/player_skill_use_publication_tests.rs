use crate::{PlayerActorContext, PlayerId, WorldCommand, ZoneKey};
use nro_domain::{MapId, SkillTemplateId, ZoneId};
use std::collections::HashMap;

#[test]
fn skill_use_publication_jointly_guards_source_and_recipient_without_duplicate_locks() {
    let zone = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut owner = PlayerActorContext::for_encoding(zone);
    owner.issue(1, Some(zone));
    owner.seal(PlayerId(101), HashMap::new());
    let source = owner.publication.as_ref().unwrap().clone();
    let action = source
        .capture_combat_authorization()
        .unwrap()
        .authorize(WorldCommand::SelectSkill {
            player_id: PlayerId(101),
            template_id: SkillTemplateId(19),
        })
        .unwrap();
    let mut peer = PlayerActorContext::for_encoding(zone);
    peer.issue(1, Some(zone));
    peer.seal(PlayerId(202), HashMap::new());
    let recipient = peer.publication.as_ref().unwrap().clone();
    assert_eq!(
        action.publish_with_recipients(&[source.clone(), recipient.clone()], || 11),
        Some(11)
    );
    peer.issue(2, None);
    assert_eq!(
        action.publish_with_recipients(&[recipient], || panic!("stale recipient enqueue ran")),
        None::<()>
    );
    assert_eq!(
        action.publish_with_recipients(std::slice::from_ref(&source), || 12),
        Some(12)
    );
    owner.issue(2, None);
    assert_eq!(
        action.publish_with_recipients(&[source], || panic!("stale source enqueue ran")),
        None::<()>
    );
}
