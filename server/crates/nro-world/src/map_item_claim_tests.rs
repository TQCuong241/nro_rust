use super::*;
use nro_domain::{ClanId, ZoneId};

fn fixture() -> (World, ZoneKey, MapItem) {
    let key = ZoneKey {
        map_id: MapId(0),
        zone_id: ZoneId(0),
    };
    let mut world = World::new();
    let mut zone = Zone::new(key.map_id, key.zone_id);
    zone.join(WorldPlayer::new(
        PlayerId(1),
        Position { x: 10, y: 10 },
        CombatStats {
            hp: 100,
            max_hp: 100,
            mp: 100,
            max_mp: 100,
            attack: 10,
            defense: 0,
            critical_percent: 0,
        },
    ))
    .unwrap();
    let item = MapItem {
        id: 7,
        template_id: ItemTemplateId(0),
        template_name: "claim".to_owned(),
        item_type: 0,
        quantity: 1,
        position: Position { x: 10, y: 10 },
        owner: Some(PlayerId(1)),
        clan_id: Some(ClanId(2)),
        options: vec![ItemOption {
            option_id: 47,
            param: 123,
        }],
        created_at_ms: 1234,
    };
    zone.items.push(item.clone());
    world.add_zone(zone).unwrap();
    world.player_locations.insert(PlayerId(1), key);
    (world, key, item)
}

#[test]
fn pickup_claim_delivers_once_and_publishes_only_after_delivery() {
    let (mut world, key, item) = fixture();
    let claim = MapItemClaim::default();
    let response = world
        .claim_map_item(PlayerId(1), key, &item, claim.clone())
        .unwrap();
    assert!(response.updates.is_empty());
    assert!(world.resolve_map_item_claims().is_empty());
    assert!(world.pick_map_item(PlayerId(1), item.id as i16).is_err());
    assert_eq!(
        claim.deliver(|delivered| Ok::<_, ()>(delivered.clone())),
        Some(Ok(item))
    );
    assert_eq!(claim.deliver(|_| Ok::<_, ()>(())), None);
    claim.cancel();
    let updates = world.resolve_map_item_claims();
    assert!(matches!(updates[0].event, WorldEvent::MapItemPicked { .. }));
    assert!(world.zones[&key].items.is_empty());
    assert!(world.zones[&key].reserved_item_ids.is_empty());
    assert!(world.resolve_map_item_claims().is_empty());
}

#[test]
fn pickup_claim_failed_delivery_restores_exact_item_once() {
    let (mut world, key, item) = fixture();
    let claim = MapItemClaim::default();
    world
        .claim_map_item(PlayerId(1), key, &item, claim.clone())
        .unwrap();
    assert!(world.zones[&key].reserved_item_ids.contains(&item.id));
    assert_eq!(claim.deliver(|_| Err::<(), _>("full")), Some(Err("full")));
    let updates = world.resolve_map_item_claims();
    assert!(matches!(
        updates[0].event,
        WorldEvent::MapItemDropped { .. }
    ));
    assert_eq!(world.zones[&key].items, vec![item]);
    assert!(world.resolve_map_item_claims().is_empty());
}

#[test]
fn pickup_claim_orphan_and_cancelled_request_cannot_lose_item() {
    let (mut world, key, item) = fixture();
    let claim = MapItemClaim::default();
    claim.cancel();
    assert_eq!(
        world.claim_map_item(PlayerId(1), key, &item, claim),
        Err(WorldError::CommandCancelled)
    );
    let claim = MapItemClaim::default();
    world
        .claim_map_item(PlayerId(1), key, &item, claim.clone())
        .unwrap();
    drop(claim);
    world.resolve_map_item_claims();
    assert_eq!(world.zones[&key].items, vec![item]);
}

#[test]
fn pickup_claim_rejects_reused_id_and_changed_zone() {
    let (mut world, key, item) = fixture();
    let mut stale = item.clone();
    stale.created_at_ms += 1;
    assert!(
        world
            .claim_map_item(PlayerId(1), key, &stale, MapItemClaim::default())
            .is_err()
    );
    let wrong = ZoneKey {
        zone_id: ZoneId(1),
        ..key
    };
    assert!(
        world
            .claim_map_item(PlayerId(1), wrong, &item, MapItemClaim::default())
            .is_err()
    );
    assert_eq!(world.zones[&key].items, vec![item]);
}

#[test]
fn pickup_claim_cannot_restore_an_item_after_explicit_map_clear() {
    let (mut world, key, item) = fixture();
    let claim = MapItemClaim::default();
    world
        .claim_map_item(PlayerId(1), key, &item, claim.clone())
        .unwrap();
    world.clear_map_items(key).unwrap();
    assert_eq!(claim.deliver(|_| Ok::<_, ()>(())), None);
    assert!(world.resolve_map_item_claims().is_empty());
    assert!(world.zones[&key].items.is_empty());
}
