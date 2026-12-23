#[test]
fn santa_is_visible_in_villages_kame_guru_and_black_cliff() {
    let mut player = player();
    for map in [0, 5, 7, 13, 14, 20] {
        player.map_id = MapId(map);
        assert!(java_npc_visible_to_player(
            &player,
            nro_domain::NpcTemplateId(39)
        ));
    }
    for map in [1, 4, 6, 12, 19, 21, 22, 23, 33] {
        player.map_id = MapId(map);
        assert!(!java_npc_visible_to_player(
            &player,
            nro_domain::NpcTemplateId(39)
        ));
    }
}

#[test]
fn santa_locations_encode_the_existing_client_npc_packet_layout() {
    let mut catalog = GameCatalog::default();
    let santa = nro_domain::NpcTemplateId(39);
    catalog.npcs.insert(
        santa,
        nro_data::NpcTemplate {
            id: santa,
            name: "Santa".to_owned(),
            head: 300,
            body: 301,
            leg: 302,
            avatar: 2993,
        },
    );
    for (map_id, position) in [
        (5, Position { x: 440, y: 504 }),
        (13, Position { x: 440, y: 384 }),
        (20, Position { x: 916, y: 360 }),
    ] {
        let mut player = player();
        player.map_id = MapId(map_id);
        catalog.maps.insert(
            player.map_id,
            MapTemplate {
                id: player.map_id,
                name: "Santa map".to_owned(),
                planet: 0,
                zones: 1,
                max_players_per_zone: 12,
                map_type: 0,
                bg_type: 0,
                tile_id: 1,
                bg_id: 0,
                mob_spawns: Vec::new(),
                mob_ids: Vec::new(),
                waypoints: Vec::new(),
                npc_ids: vec![santa],
                npc_spawns: vec![nro_data::NpcSpawn {
                    template_id: santa,
                    position,
                }],
                effects: Vec::new(),
            },
        );
        let message = encode_map_info(
            &catalog,
            Path::new("__santa_packet_no_background__"),
            &player,
        )
        .unwrap();
        assert_eq!(message.command, -24);
        let mut reader = message.reader();
        assert_eq!(reader.read_u8().unwrap(), map_id as u8);
        for _ in 0..4 {
            reader.read_i8().unwrap();
        }
        assert_eq!(reader.read_utf().unwrap(), "Santa map");
        reader.read_u8().unwrap();
        reader.read_i16().unwrap();
        reader.read_i16().unwrap();
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_u8().unwrap(), 1);
        assert_eq!(reader.read_i16().unwrap(), position.x);
        assert_eq!(reader.read_i16().unwrap(), position.y);
        assert_eq!(reader.read_u8().unwrap(), 39);
        assert_eq!(reader.read_i16().unwrap(), 2993);
        assert_eq!(reader.read_u8().unwrap(), 0);
        assert_eq!(reader.read_u16().unwrap(), 0);
        assert_eq!(reader.read_u16().unwrap(), 0);
        for _ in 0..3 {
            assert_eq!(reader.read_u8().unwrap(), 0);
        }
        assert_eq!(reader.remaining(), 0);
    }
}
