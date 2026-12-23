use nro_domain::{MapId, PetStatus, PlayerId, ZoneId};
use nro_services::encode_targeted_world_update;
use nro_world::{PetActorContext, WorldEvent, WorldUpdate, ZoneKey};

#[test]
fn pet_equipment_recovery_publishes_the_pet_not_the_owner_through_two_trillion() {
    let zone = ZoneKey {
        map_id: MapId(20),
        zone_id: ZoneId(0),
    };
    for hp in [
        407,
        i64::from(i32::MAX),
        i64::from(i32::MAX) + 1,
        2_000_000_000_000,
    ] {
        let update = WorldUpdate {
            recipients: vec![PlayerId(101), PlayerId(102)],
            event: WorldEvent::PetPointsRecovered {
                master_id: PlayerId(101),
                pet_id: PlayerId(-101),
                zone,
                actor: PetActorContext::for_encoding(zone),
                session_id: 701,
                hp,
                mp: 494,
                max_hp: 2_000_000_000_000,
                status: PetStatus::Protect,
                combat_version: 2,
            },
        };
        let messages = encode_targeted_world_update(&update).unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].recipients, update.recipients);
        assert_eq!(messages[0].message.command, -30);
        let message = messages[0].message.clone().with_wide_stats();
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), 14);
        assert_eq!(reader.read_i32().unwrap(), -101);
        assert_eq!(reader.read_i64().unwrap(), hp);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_i64().unwrap(), 2_000_000_000_000);
        assert_eq!(reader.remaining(), 0);
    }
}
