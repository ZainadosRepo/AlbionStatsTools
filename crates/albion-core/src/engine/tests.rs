use super::*;
use crate::events::{encode_telemetry_event_to_photon, EffectOrigin, EffectType};
use crate::photon::{build_photon_fragmented_packets, build_photon_udp_packet};

/// Made-up numbers: they match the simulated packets, not the game.
const EMBEDDED: &str = include_str!("../../testdata/catalog.json");

#[test]
fn wire_simulation_computes_damage_heal_overheal_fame_and_loot() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000_000);

    let processed = engine.run_wire_simulation_scenario(1_000_000);
    assert!(processed >= 18);

    let snap = engine.snapshot(1_025_000);
    assert_eq!(snap.local_player.username, "Aurelia");
    assert_eq!(snap.meter_players.len(), 5);

    // Aurelia top damage: 1840 + 920 + 2630 = 5390
    let aurelia = snap
        .meter_players
        .iter()
        .find(|p| p.name == "Aurelia")
        .unwrap();
    assert_eq!(aurelia.damage, 5_390);
    assert_eq!(aurelia.taken_damage, 640);
    assert!(aurelia.dps > 300.0);

    // Seraphina healing: 980 + 440 = 1420 heal, 520 overheal => 520 / 1940 = 26.804%
    let seraphina = snap
        .meter_players
        .iter()
        .find(|p| p.name == "Seraphina")
        .unwrap();
    assert_eq!(seraphina.heal, 1_420);
    assert_eq!(seraphina.overhealed, 520);
    assert!((seraphina.overheal_percent - 26.8041).abs() < 0.01);

    // Vesper weapon inferred from spell 2604 (Shadowcaller T8.2)
    let vesper = snap
        .meter_players
        .iter()
        .find(|p| p.name == "Vesper")
        .unwrap();
    assert_eq!(vesper.weapon_unique_name, "T8_MAIN_CURSEDSTAFF_AVALON@2");

    // Session stats
    assert_eq!(snap.session.fame, 64_800.0);
    assert_eq!(snap.session.kills, 1);
    assert_eq!(snap.dungeons.len(), 1);
    assert_eq!(snap.dungeons[0].chests_opened, 1);
    assert_eq!(snap.dungeons[0].caged_wisps_opened, 1);
    assert_eq!(snap.gathering_totals.total_nodes, 2);
    assert_eq!(snap.gathering_totals.ore, 8);
    assert_eq!(snap.gathering_totals.fiber, 6);
    assert_eq!(snap.loot_log.len(), 1);
    assert_eq!(snap.market_orders.len(), 2);
    assert_eq!(snap.mail_notifications.len(), 1);
}

/// `panic = "abort"` turns any parser panic into a crash that one bad datagram can trigger.
#[test]
fn survives_random_and_damaged_datagrams() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let messages: Vec<crate::photon::PhotonMessage> = {
        use crate::photon::PhotonMessage;
        use crate::protocol16::{EventDataPayload, ParameterTable, Protocol16Value};
        [1i16, 6, 27, 29, 46, 61, 82, 90, 200, 256, 500]
            .into_iter()
            .map(|code| {
                let mut parameters = ParameterTable::new();
                parameters.insert(0, Protocol16Value::Long(101));
                parameters.insert(1, Protocol16Value::String("Aurelia".into()));
                parameters.insert(2, Protocol16Value::ByteArray(vec![7; 16]));
                parameters.insert(252, Protocol16Value::Short(code));
                PhotonMessage::EventData(EventDataPayload {
                    code: 1,
                    parameters,
                })
            })
            .collect()
    };
    let valid = [
        // No CRC: a damaged packet would be rejected before reaching the parsers.
        build_photon_udp_packet(&messages, false, false, 7),
        build_photon_udp_packet(&messages[..3], false, true, 8),
    ];

    let mut engine = AnalyzerEngine::new(Catalog::from_json_str(EMBEDDED).unwrap(), 1_000);
    for round in 0..40_000u64 {
        let datagram = if round % 4 == 0 {
            (0..next() % 300).map(|_| next() as u8).collect()
        } else {
            let mut bytes = valid[(round % 2) as usize].clone();
            for _ in 0..1 + next() % 6 {
                let at = next() as usize % bytes.len();
                bytes[at] = match next() % 3 {
                    0 => 0xFF,
                    1 => 0x00,
                    _ => next() as u8,
                };
            }
            if next() % 3 == 0 {
                bytes.truncate(next() as usize % (bytes.len() + 1));
            }
            bytes
        };
        engine.ingest_udp_payload(&datagram, 1_000 + round);
        let _ = crate::protocol16::Protocol16Reader::new(&datagram).read_event_data(0);
        let _ = crate::protocol18::Protocol18Reader::new(&datagram).read_event_data(0);
    }
    let _ = engine.snapshot(50_000);
}

#[test]
fn deduplicates_identical_loot_events_within_two_seconds() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 10_000);
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::PartyPlayerJoined {
            party_object_id: 900,
            user_guid: Guid16([0x21; 16]),
            username: "Aurelia".into(),
        },
        10_100,
    );

    let ev = AlbionTelemetryEvent::OtherGrabbedLoot {
        object_id: 50,
        looted_from_name: "Boss".into(),
        looted_by_name: "Aurelia".into(),
        is_silver: false,
        item_index: 1003,
        quantity: 1,
    };
    engine.ingest_telemetry_event(ev.clone(), 10_500);
    engine.ingest_telemetry_event(ev.clone(), 11_800); // +1.3s -> ignored as duplicate
    engine.ingest_telemetry_event(ev, 13_000); // +2.5s -> recorded

    let snap = engine.snapshot(14_000);
    assert_eq!(snap.loot_log.len(), 2);
    let csv = engine.export_loot_csv();
    assert!(csv.contains("T8_2H_DUALSWORD@2"));
}

#[test]
fn exports_and_restores_persisted_session_history() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog.clone(), 1_000);
    engine.run_wire_simulation_scenario(1_000);
    let saved_snap = engine.take_snapshot(Some("Boss Brumes".into()), 20_000);
    assert!(saved_snap.is_some());
    let saved_sess = engine.archive_session(Some("Soirée Brumes".into()), 25_000);
    assert!(saved_sess.is_some());
    assert!(!engine.has_session_activity());

    let exported = engine.export_history();
    assert_eq!(exported.snapshots.len(), 1);
    assert_eq!(exported.archived_sessions.len(), 1);
    assert_eq!(exported.dungeons.len(), 1);
    assert_eq!(exported.loot_log.len(), 1);

    let mut fresh = AnalyzerEngine::new(catalog, 50_000);
    fresh.restore_history(exported);
    let restored = fresh.snapshot(50_000);
    assert_eq!(restored.snapshots.len(), 1);
    assert_eq!(restored.snapshots[0].label, "Boss Brumes");
    assert_eq!(restored.archived_sessions.len(), 1);
    assert_eq!(restored.archived_sessions[0].label, "Soirée Brumes");
    assert!(restored.archived_sessions[0].fame > 0.0);
    assert_eq!(restored.dungeons.len(), 1);
    assert!(!restored.dungeons[0].is_active);
    assert_eq!(restored.loot_log.len(), 1);

    let sess_id = restored.archived_sessions[0].id.clone();
    assert!(fresh.delete_archived_session(&sess_id));
    assert!(fresh.snapshot(50_000).archived_sessions.is_empty());
}

#[test]
fn entries_saved_under_the_same_id_by_older_versions_are_told_apart() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog.clone(), 1_000);
    engine.run_wire_simulation_scenario(1_000);
    engine.take_snapshot(None, 20_000).unwrap();
    engine.archive_session(None, 25_000).unwrap();
    let mut history = engine.export_history();
    history.snapshots.push(history.snapshots[0].clone());
    let twin = history.archived_sessions[0].clone();
    history.archived_sessions.push(twin);
    history.loot_log.push(history.loot_log[0].clone());

    let mut restarted = AnalyzerEngine::new(catalog, 50_000);
    restarted.restore_history(history);
    restarted.run_wire_simulation_scenario(50_000);
    restarted.take_snapshot(None, 70_000).unwrap();
    restarted.archive_session(None, 75_000).unwrap();

    let snap = restarted.snapshot(76_000);
    assert_eq!(snap.snapshots.len(), 3);
    assert_eq!(snap.archived_sessions.len(), 3);
    for listed in &snap.snapshots {
        let fight = restarted.meter_snapshot(&listed.id).unwrap();
        assert_eq!(MeterSnapshotSummary::from(fight), *listed);
        assert!(!fight.players.is_empty());
    }
    for listed in &snap.archived_sessions {
        let session = restarted.archived_session(&listed.id).unwrap();
        assert_eq!(ArchivedSessionSummary::from(session), *listed);
        assert!(!session.combat_players.is_empty());
    }
    assert!(restarted.archived_session("sess-0").is_none());
    let loot_ids: HashSet<u64> = snap.loot_log.iter().map(|l| l.id).collect();
    assert_eq!(loot_ids.len(), snap.loot_log.len());
    assert!(restarted.delete_snapshot(&snap.snapshots[1].id));
    assert!(restarted.delete_archived_session(&snap.archived_sessions[1].id));
    let after = restarted.snapshot(77_000);
    assert_eq!(after.snapshots.len(), 2);
    assert_eq!(after.archived_sessions.len(), 2);
}

#[test]
fn reads_a_history_saved_with_the_former_price_estimates() {
    let history: PersistedHistory = serde_json::from_str(
        r#"{
            "snapshots": [],
            "gatheringTotals": {"totalNodes":1,"totalResources":4,"totalEstimatedSilver":9000,
                "wood":0,"ore":4,"fiber":0,"hide":0,"rock":0,"fish":0},
            "lootLog": [{"id":1,"timestampMs":1,"lootedBy":"Aurelia","lootedFrom":"@MOB",
                "itemIndex":1003,"uniqueName":"T8_2H_DUALSWORD@2","nameFr":"Epées","nameEn":"Swords",
                "quantity":1,"isSilver":false,"estimatedSilver":16000}]
        }"#,
    )
    .unwrap();
    assert_eq!(history.gathering_totals.ore, 4);
    assert_eq!(history.loot_log[0].quantity, 1);
}

#[test]
fn auto_snapshots_combat_on_exit_without_duplicates() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000);
    engine.run_wire_simulation_scenario(1_000);
    assert!(engine.take_dirty_history());
    assert!(!engine.take_dirty_history());

    // Leaving combat should archive an Auto snapshot once
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::InCombatStateUpdate {
            object_id: 101,
            in_active_combat: false,
            in_passive_combat: false,
        },
        25_000,
    );
    assert!(engine.take_dirty_history());
    let snap = engine.snapshot(25_500);
    assert_eq!(snap.snapshots.len(), 1);
    assert!(snap.snapshots[0].label.starts_with("Auto • "));
}

#[test]
fn enforces_strict_party_isolation_and_ignores_enemy_or_radar_events() {
    use crate::photon::PhotonMessage;
    use crate::protocol16::{EventDataPayload, ParameterTable, Protocol16Value};

    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000);

    let g_self = Guid16([0xAA; 16]);
    let g_enemy = Guid16([0xBB; 16]);
    let g_ally = Guid16([0xCC; 16]);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::JoinResponse {
            user_object_id: 101,
            user_guid: g_self,
            username: "Aurelia".into(),
            map_index: "3005".into(),
            main_map_index: "3005".into(),
            guild_name: "Aegis".into(),
            alliance_name: String::new(),
            current_focus_points: 10_000.0,
            max_focus_points: 30_000.0,
            silver: FixPoint::from_f64(1_000_000.0),
            gold: FixPoint::from_f64(0.0),
            learning_points: FixPoint::from_f64(0.0),
            reputation: 0.0,
            is_respec_active: false,
        },
        1_100,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ChangeClusterResponse {
            index: "MISTS_SOLO_T8".into(),
            world_map_data_type: "mists".into(),
            island_name: String::new(),
            mists_dungeon_tier: 8,
        },
        1_200,
    );

    // Nearby hostile/third-party player packets arriving over UDP
    let third_party_events = [
        AlbionTelemetryEvent::NewCharacter {
            object_id: 999,
            name: "GankerX".into(),
            guid: g_enemy,
            guild_name: "Hostile".into(),
            equipment: CharacterEquipment {
                main_hand: 1004,
                chest: 1302,
                potion: 1801,
                buff_food: 1901,
                ..CharacterEquipment::default()
            },
        },
        AlbionTelemetryEvent::ActiveSpellEffectsUpdate {
            causer_id: 888, // Off-screen unknown caster
            spell_indices: vec![2604],
        },
        AlbionTelemetryEvent::HealthUpdate(HealthTick {
            affected_object_id: 5000,
            timestamp: 1,
            health_change: -1_500.0,
            new_health_value: 3_500.0,
            effect_type: EffectType::Physical,
            effect_origin: EffectOrigin::Direct,
            causer_id: 999,
            causing_spell_index: 2404,
        }),
        AlbionTelemetryEvent::HarvestFinished {
            user_object_id: 999,
            harvest_object_id: 9001,
            item_id: 4011,
            standard_amount: 4,
            collector_bonus_amount: 1,
            premium_bonus_amount: 1,
        },
        AlbionTelemetryEvent::TakeSilver {
            object_id: 999,
            target_entity_id: 5000,
            yield_pre_tax: FixPoint::from_f64(25_000.0),
            guild_tax: FixPoint::from_f64(0.0),
            cluster_tax: FixPoint::from_f64(0.0),
            is_premium_bonus: false,
        },
        AlbionTelemetryEvent::UpdateFame {
            object_id: 999,
            total_player_fame: FixPoint::from_f64(100_000.0),
            fame_with_zone_multiplier: FixPoint::from_f64(15_000.0),
            zone_fame: FixPoint::from_f64(10_000.0),
            is_premium_bonus: false,
            satchel_fame: FixPoint::from_f64(0.0),
            bonus_factor: 1.0,
        },
        AlbionTelemetryEvent::OtherGrabbedLoot {
            object_id: 8001,
            looted_from_name: "Coffre".into(),
            looted_by_name: "GankerX".into(),
            is_silver: false,
            item_index: 1004,
            quantity: 1,
        },
    ];
    for (idx, ev) in third_party_events.into_iter().enumerate() {
        engine.ingest_telemetry_event(ev, 2_000 + (idx as u64) * 100);
    }

    // Raw EV_NEW_MISTS_CAGED_WISP (500) and Move (code 3) packets must be ignored at decode
    let mut wisp_spawn_params = ParameterTable::new();
    wisp_spawn_params.insert(0, Protocol16Value::Long(7777));
    wisp_spawn_params.insert(252, Protocol16Value::Short(500));
    let wisp_spawn_msg = PhotonMessage::EventData(EventDataPayload {
        code: 1,
        parameters: wisp_spawn_params,
    });
    let move_msg = PhotonMessage::EventData(EventDataPayload {
        code: 3,
        parameters: ParameterTable::new(),
    });
    let raw_pkt = build_photon_udp_packet(&[wisp_spawn_msg, move_msg], true, false, 77);
    assert_eq!(engine.ingest_udp_payload(&raw_pkt, 3_000), 0);

    let snap = engine.snapshot(3_500);
    assert_eq!(snap.inspected_players.len(), 1);
    assert_eq!(snap.inspected_players[0].name, "Aurelia");
    assert!(snap.meter_players.is_empty());
    assert!(snap.gathering_log.is_empty());
    assert_eq!(snap.gathering_totals.total_nodes, 0);
    assert_eq!(snap.session.silver, 0.0);
    assert_eq!(snap.session.fame, 0.0);
    assert!(snap.loot_log.is_empty());
    assert_eq!(snap.dungeons[0].caged_wisps_opened, 0);

    // Nearby player joins party -> becomes visible in Party Inspect, then leaves -> hidden again
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::NewCharacter {
            object_id: 202,
            name: "FriendlyAlly".into(),
            guid: g_ally,
            guild_name: "Aegis".into(),
            equipment: CharacterEquipment {
                main_hand: 1061,
                ..CharacterEquipment::default()
            },
        },
        4_000,
    );
    assert_eq!(engine.snapshot(4_100).inspected_players.len(), 1);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::PartyPlayerJoined {
            party_object_id: 900,
            user_guid: g_ally,
            username: "FriendlyAlly".into(),
        },
        4_200,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::OtherGrabbedLoot {
            object_id: 8002,
            looted_from_name: "Coffre".into(),
            looted_by_name: "FriendlyAlly".into(),
            is_silver: false,
            item_index: 1004,
            quantity: 1,
        },
        4_300,
    );
    let snap_grouped = engine.snapshot(4_400);
    assert_eq!(snap_grouped.inspected_players.len(), 2);
    assert!(snap_grouped
        .inspected_players
        .iter()
        .any(|p| p.name == "FriendlyAlly"));
    assert_eq!(snap_grouped.loot_log.len(), 1);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::PartyPlayerLeft {
            party_object_id: 900,
            user_guid: g_ally,
        },
        4_500,
    );
    assert_eq!(engine.snapshot(4_600).inspected_players.len(), 1);
}

/// "Aurelia" (object 101) grouped with "Borin" (object 202).
fn engine_with_group() -> AnalyzerEngine {
    let mut engine = AnalyzerEngine::new(Catalog::from_json_str(EMBEDDED).unwrap(), 1_000);
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::JoinResponse {
            user_object_id: 101,
            user_guid: Guid16([0xAA; 16]),
            username: "Aurelia".into(),
            map_index: "3005".into(),
            main_map_index: "3005".into(),
            guild_name: String::new(),
            alliance_name: String::new(),
            current_focus_points: 0.0,
            max_focus_points: 0.0,
            silver: FixPoint::from_f64(0.0),
            gold: FixPoint::from_f64(0.0),
            learning_points: FixPoint::from_f64(0.0),
            reputation: 0.0,
            is_respec_active: false,
        },
        1_000,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::PartyJoined {
            party_object_id: 900,
            members: vec![
                (Guid16([0xAA; 16]), "Aurelia".into()),
                (Guid16([0xCC; 16]), "Borin".into()),
            ],
        },
        1_000,
    );
    engine.ingest_telemetry_event(seen(202, 0xCC, "Borin"), 1_000);
    engine
}

fn seen(object_id: i64, guid: u8, name: &str) -> AlbionTelemetryEvent {
    AlbionTelemetryEvent::NewCharacter {
        object_id,
        name: name.into(),
        guid: Guid16([guid; 16]),
        guild_name: String::new(),
        equipment: CharacterEquipment::default(),
    }
}

fn hit_by(causer_id: i64) -> AlbionTelemetryEvent {
    AlbionTelemetryEvent::HealthUpdate(HealthTick {
        affected_object_id: 5000,
        timestamp: 1,
        health_change: -100.0,
        new_health_value: 900.0,
        effect_type: EffectType::Physical,
        effect_origin: EffectOrigin::Direct,
        causer_id,
        causing_spell_index: 2404,
    })
}

fn measured_names(engine: &AnalyzerEngine) -> Vec<String> {
    let mut names: Vec<String> = engine
        .snapshot(9_000)
        .meter_players
        .into_iter()
        .map(|p| p.name)
        .collect();
    names.sort();
    names
}

#[test]
fn stops_measuring_the_group_once_the_player_left_it() {
    let leaves = [
        AlbionTelemetryEvent::PartyPlayerLeft {
            party_object_id: 900,
            user_guid: Guid16([0xAA; 16]),
        },
        AlbionTelemetryEvent::PartyJoined {
            party_object_id: 901,
            members: vec![(Guid16([0xAA; 16]), "Aurelia".into())],
        },
    ];
    for leave in leaves {
        let mut engine = engine_with_group();
        engine.ingest_telemetry_event(hit_by(202), 2_000);
        assert_eq!(measured_names(&engine), ["Borin"]);

        engine.ingest_telemetry_event(leave, 3_000);
        engine.reset_meter();
        engine.ingest_telemetry_event(hit_by(202), 4_000);
        engine.ingest_telemetry_event(hit_by(101), 4_100);
        engine.ingest_telemetry_event(
            AlbionTelemetryEvent::OtherGrabbedLoot {
                object_id: 8001,
                looted_from_name: "@MOB_UNDEAD".into(),
                looted_by_name: "Borin".into(),
                is_silver: false,
                item_index: 1004,
                quantity: 1,
            },
            4_200,
        );
        assert_eq!(measured_names(&engine), ["Aurelia"]);
        assert!(engine.snapshot(9_000).loot_log.is_empty());
    }
}

#[test]
fn a_stranger_reusing_an_object_id_is_not_taken_for_the_player_or_the_group() {
    for reused_id in [101, 202] {
        let mut engine = engine_with_group();
        engine.ingest_telemetry_event(seen(reused_id, 0xBB, "Stranger"), 2_000);
        engine.ingest_telemetry_event(hit_by(reused_id), 2_100);
        assert!(measured_names(&engine).is_empty());
        assert_eq!(engine.snapshot(9_000).local_player.username, "Aurelia");
    }

    // The displaced member is found again, with what was measured before, under a new id.
    let mut engine = engine_with_group();
    engine.ingest_telemetry_event(hit_by(202), 2_000);
    engine.ingest_telemetry_event(seen(202, 0xBB, "Stranger"), 2_100);
    engine.ingest_telemetry_event(seen(303, 0xCC, "Borin"), 2_200);
    engine.ingest_telemetry_event(hit_by(303), 2_300);
    engine.ingest_telemetry_event(hit_by(202), 2_400);
    let snap = engine.snapshot(9_000);
    assert_eq!(snap.meter_players.len(), 1);
    assert_eq!(snap.meter_players[0].name, "Borin");
    assert_eq!(snap.meter_players[0].damage, 200);
}

#[test]
fn hides_the_name_of_a_looted_player_outside_the_group() {
    let mut engine = engine_with_group();
    for (source, object_id) in [
        ("Victim", 1),
        ("OtherVictim", 2),
        ("Borin", 3),
        ("@MOB_UNDEAD", 4),
    ] {
        engine.ingest_telemetry_event(
            AlbionTelemetryEvent::OtherGrabbedLoot {
                object_id,
                looted_from_name: source.into(),
                looted_by_name: "Aurelia".into(),
                is_silver: false,
                item_index: 1004,
                quantity: 1,
            },
            2_000,
        );
    }

    let sources: Vec<String> = engine
        .snapshot(9_000)
        .loot_log
        .into_iter()
        .map(|l| l.looted_from)
        .collect();
    assert_eq!(
        sources,
        ["@MOB_UNDEAD", "Borin", OUTSIDE_GROUP, OUTSIDE_GROUP]
    );
    let history = serde_json::to_string(&engine.export_history()).unwrap();
    assert!(!history.contains("Victim"));
    assert!(!engine.export_loot_csv().contains("Victim"));
}

#[test]
fn records_nobody_until_the_local_player_is_known() {
    let mut engine = AnalyzerEngine::new(Catalog::from_json_str(EMBEDDED).unwrap(), 1_000);

    let nearby_player_events = [
        AlbionTelemetryEvent::InCombatStateUpdate {
            object_id: 999,
            in_active_combat: true,
            in_passive_combat: false,
        },
        AlbionTelemetryEvent::HealthUpdate(HealthTick {
            affected_object_id: 5000,
            timestamp: 1,
            health_change: -1_500.0,
            new_health_value: 3_500.0,
            effect_type: EffectType::Physical,
            effect_origin: EffectOrigin::Direct,
            causer_id: 999,
            causing_spell_index: 2404,
        }),
        AlbionTelemetryEvent::HarvestFinished {
            user_object_id: 999,
            harvest_object_id: 9001,
            item_id: 4011,
            standard_amount: 4,
            collector_bonus_amount: 1,
            premium_bonus_amount: 1,
        },
        AlbionTelemetryEvent::TakeSilver {
            object_id: 999,
            target_entity_id: 5000,
            yield_pre_tax: FixPoint::from_f64(25_000.0),
            guild_tax: FixPoint::from_f64(0.0),
            cluster_tax: FixPoint::from_f64(0.0),
            is_premium_bonus: false,
        },
        AlbionTelemetryEvent::UpdateFame {
            object_id: 999,
            total_player_fame: FixPoint::from_f64(100_000.0),
            fame_with_zone_multiplier: FixPoint::from_f64(15_000.0),
            zone_fame: FixPoint::from_f64(10_000.0),
            is_premium_bonus: false,
            satchel_fame: FixPoint::from_f64(0.0),
            bonus_factor: 1.0,
        },
        AlbionTelemetryEvent::OtherGrabbedLoot {
            object_id: 8001,
            looted_from_name: "Coffre".into(),
            looted_by_name: "GankerX".into(),
            is_silver: false,
            item_index: 1004,
            quantity: 1,
        },
    ];
    for event in nearby_player_events {
        engine.ingest_telemetry_event(event, 1_100);
    }

    let snap = engine.snapshot(1_200);
    assert_eq!(snap.local_player.object_id, 0);
    assert!(snap.meter_players.is_empty());
    assert!(snap.inspected_players.is_empty());
    assert!(snap.gathering_log.is_empty());
    assert!(snap.loot_log.is_empty());
    assert_eq!(snap.session.fame, 0.0);
    assert_eq!(snap.session.silver, 0.0);
}

#[test]
fn clears_session_data_and_identifies_the_character_mid_session() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000);

    // 1. Play a scenario with a dungeon, harvests and loot
    engine.run_wire_simulation_scenario(1_000);
    let snap = engine.snapshot(2_000);
    assert!(!snap.dungeons.is_empty());
    assert!(!snap.gathering_log.is_empty());
    assert!(!snap.loot_log.is_empty());
    assert!(snap.session.fame > 0.0);

    // 2. Individual clear operations
    engine.clear_dungeons();
    assert!(engine.snapshot(2_100).dungeons.is_empty());

    engine.clear_gathering();
    let snap_g = engine.snapshot(2_200);
    assert!(snap_g.gathering_log.is_empty());
    assert_eq!(snap_g.gathering_totals.total_nodes, 0);

    engine.clear_loot();
    assert!(engine.snapshot(2_300).loot_log.is_empty());

    // 3. Reset the whole session
    engine.reset_session(3_000);
    let snap_empty = engine.snapshot(3_100);
    assert_eq!(snap_empty.session.fame, 0.0);
    assert_eq!(snap_empty.session.silver, 0.0);
    assert!(snap_empty.dungeons.is_empty());
    assert!(snap_empty.gathering_log.is_empty());
    assert!(snap_empty.loot_log.is_empty());

    // 4. App started mid-session: the wallet packet identifies the character
    let mut fresh = AnalyzerEngine::new(Catalog::from_json_str(EMBEDDED).unwrap(), 4_000);
    assert_eq!(fresh.local_player.object_id, 0);
    fresh.ingest_telemetry_event(
        AlbionTelemetryEvent::UpdateMoney {
            object_id: 4242,
            current_player_silver: FixPoint::from_f64(51_000.0),
        },
        4_000,
    );
    assert_eq!(fresh.local_player.object_id, 4242);

    fresh.ingest_telemetry_event(
        AlbionTelemetryEvent::HealthUpdate(HealthTick {
            affected_object_id: 8888,
            timestamp: 4_050,
            health_change: -850.0,
            new_health_value: 2_000.0,
            effect_type: EffectType::Physical,
            effect_origin: EffectOrigin::Direct,
            causer_id: 4242,
            causing_spell_index: 2404,
        }),
        4_050,
    );
    let snap_combat = fresh.snapshot(4_100);
    assert_eq!(snap_combat.total_party_damage, 850);
    assert_eq!(snap_combat.meter_players.len(), 1);
    assert!(snap_combat.meter_players[0].is_self);
}

#[test]
fn resolves_dynamic_instance_cluster_ids_and_tier_hints() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::JoinResponse {
            user_object_id: 10,
            user_guid: Guid16([0x11; 16]),
            username: "Scout".into(),
            map_index: "@MISTS@5581349013".into(),
            main_map_index: "@MISTS@5581349013".into(),
            guild_name: String::new(),
            alliance_name: String::new(),
            current_focus_points: 0.0,
            max_focus_points: 30_000.0,
            silver: FixPoint::from_f64(0.0),
            gold: FixPoint::from_f64(0.0),
            learning_points: FixPoint::from_f64(0.0),
            reputation: 0.0,
            is_respec_active: false,
        },
        1_100,
    );
    assert_eq!(
        engine.snapshot(1_150).local_player.current_map_name_fr,
        "Brumes"
    );

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ChangeClusterResponse {
            index: "@MISTS@5581349013".into(),
            world_map_data_type: "T8_MISTS_DEFAULT".into(),
            island_name: String::new(),
            mists_dungeon_tier: 0,
        },
        1_200,
    );
    let snap_mists = engine.snapshot(1_250);
    assert_eq!(snap_mists.dungeons.len(), 1);
    assert_eq!(snap_mists.dungeons[0].kind, "mists");
    assert_eq!(snap_mists.dungeons[0].tier, 8);
    assert_eq!(snap_mists.dungeons[0].name_fr, "Brumes");
    assert!(snap_mists.dungeons[0].is_active);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::JoinResponse {
            user_object_id: 10,
            user_guid: Guid16([0x11; 16]),
            username: "Scout".into(),
            map_index: "@RANDOMDUNGEON@999".into(),
            main_map_index: String::new(),
            guild_name: String::new(),
            alliance_name: String::new(),
            current_focus_points: 0.0,
            max_focus_points: 30_000.0,
            silver: FixPoint::from_f64(0.0),
            gold: FixPoint::from_f64(0.0),
            learning_points: FixPoint::from_f64(0.0),
            reputation: 0.0,
            is_respec_active: false,
        },
        1_300,
    );
    assert_eq!(
        engine.snapshot(1_350).local_player.current_map_name_fr,
        "Donjon aléatoire"
    );

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ChangeClusterResponse {
            index: "@RANDOMDUNGEON@123456".into(),
            world_map_data_type: "HIGHLAND_RD_GROUP_T7".into(),
            island_name: String::new(),
            mists_dungeon_tier: 0,
        },
        1_400,
    );
    let snap_rd = engine.snapshot(1_450);
    assert_eq!(snap_rd.dungeons.len(), 2);
    assert_eq!(snap_rd.dungeons[0].kind, "groupDungeon");
    assert_eq!(snap_rd.dungeons[0].tier, 7);
    assert_eq!(snap_rd.dungeons[0].name_fr, "Donjon de Groupe");
    assert!(!snap_rd.dungeons[1].is_active);
}

#[test]
fn deduplicates_chest_and_wisp_updates_and_clears_sets() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ChangeClusterResponse {
            index: "@MISTS@1001".into(),
            world_map_data_type: "T8_MISTS_DEFAULT".into(),
            island_name: String::new(),
            mists_dungeon_tier: 8,
        },
        1_100,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::LootChestOpened { object_id: 7001 },
        1_200,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::LootChestOpened { object_id: 7001 },
        1_250,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::LootChestOpened { object_id: 7002 },
        1_300,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::MistsWispCageOpened { object_id: 8001 },
        1_350,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::MistsWispCageOpened { object_id: 8001 },
        1_400,
    );

    let snap1 = engine.snapshot(1_450);
    assert_eq!(snap1.dungeons[0].chests_opened, 2);
    assert_eq!(snap1.dungeons[0].caged_wisps_opened, 1);

    // Switching cluster clears deduplication sets so identical object IDs can count in the new run
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ChangeClusterResponse {
            index: "@MISTS@1002".into(),
            world_map_data_type: "T8_MISTS_DEFAULT".into(),
            island_name: String::new(),
            mists_dungeon_tier: 8,
        },
        2_000,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::LootChestOpened { object_id: 7001 },
        2_100,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::MistsWispCageOpened { object_id: 8001 },
        2_150,
    );

    let snap2 = engine.snapshot(2_200);
    assert_eq!(snap2.dungeons[0].chests_opened, 1);
    assert_eq!(snap2.dungeons[0].caged_wisps_opened, 1);

    engine.clear_dungeons();
    assert!(engine.opened_chests.is_empty());
    assert!(engine.opened_caged_wisps.is_empty());

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ChangeClusterResponse {
            index: "@MISTS@1003".into(),
            world_map_data_type: "T8_MISTS_DEFAULT".into(),
            island_name: String::new(),
            mists_dungeon_tier: 8,
        },
        3_000,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::LootChestOpened { object_id: 7001 },
        3_100,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::MistsWispCageOpened { object_id: 8001 },
        3_150,
    );
    engine.reset_session(3_200);
    assert!(engine.opened_chests.is_empty());
    assert!(engine.opened_caged_wisps.is_empty());
}

#[test]
fn parses_live_and_legacy_market_mail_formats() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ReadMailResponse {
            mail_id: 901,
            content: "2|T7_2H_CLEAVER_HELL@1|8900000000|4450000000".into(),
        },
        1_100,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ReadMailResponse {
            mail_id: 902,
            content: "4450000000|4450000000|1|T7_2H_CLEAVER_HELL@1".into(),
        },
        1_200,
    );

    let snap = engine.snapshot(1_300);
    assert_eq!(snap.mail_notifications.len(), 2);

    let legacy = &snap.mail_notifications[0];
    assert_eq!(legacy.mail_id, 902);
    assert_eq!(legacy.item_unique_name, "T7_2H_CLEAVER_HELL@1");
    assert_eq!(legacy.amount, 1);
    assert!((legacy.unit_price_silver - 445_000.0).abs() < 0.01);
    assert!((legacy.total_price_silver - 445_000.0).abs() < 0.01);

    let live = &snap.mail_notifications[1];
    assert_eq!(live.mail_id, 901);
    assert_eq!(live.item_unique_name, "T7_2H_CLEAVER_HELL@1");
    assert_eq!(live.amount, 2);
    assert!((live.unit_price_silver - 445_000.0).abs() < 0.01);
    assert!((live.total_price_silver - 890_000.0).abs() < 0.01);
}

#[test]
fn handles_cluster_transition_guid_migration_and_avoids_duplication() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000);
    let my_guid = Guid16([0x42; 16]);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::JoinResponse {
            user_object_id: 101,
            user_guid: my_guid,
            username: "Ysolde".into(),
            map_index: "0200".into(),
            main_map_index: "0200".into(),
            guild_name: "Instinct".into(),
            alliance_name: String::new(),
            current_focus_points: 10_000.0,
            max_focus_points: 30_000.0,
            silver: FixPoint::from_f64(50_000.0),
            gold: FixPoint::from_f64(0.0),
            learning_points: FixPoint::from_f64(0.0),
            reputation: 0.0,
            is_respec_active: false,
        },
        1_100,
    );
    // Placeholder `"PA"` spawn name must never overwrite real `"Ysolde"`
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::NewCharacter {
            object_id: 101,
            name: "PA".into(),
            guid: my_guid,
            guild_name: "Instinct".into(),
            equipment: CharacterEquipment {
                main_hand: 1003,
                ..Default::default()
            },
        },
        1_150,
    );
    assert_eq!(engine.snapshot(1_160).local_player.username, "Ysolde");

    // Cluster transition clears non-party transient state and awaits new object_id
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ChangeClusterResponse {
            index: "0203".into(),
            world_map_data_type: "SWAMP".into(),
            island_name: String::new(),
            mists_dungeon_tier: 0,
        },
        2_000,
    );

    // Equipment event can arrive slightly before NewCharacter on respawn
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::CharacterEquipmentChanged {
            object_id: 456,
            equipment: CharacterEquipment {
                off_hand: 1102,
                ..Default::default()
            },
            equipped_spells: vec![2104], // Infers 1003 (`T8_2H_DUALSWORD@2`)
        },
        2_050,
    );

    // NewCharacter spawns local player with new object_id=456, same GUID, and placeholder name `"PA"`
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::NewCharacter {
            object_id: 456,
            name: "PA".into(),
            guid: my_guid,
            guild_name: "Instinct".into(),
            equipment: CharacterEquipment::default(),
        },
        2_100,
    );

    assert_eq!(engine.local_player.object_id, 456);
    let snap1 = engine.snapshot(2_150);
    assert_eq!(snap1.local_player.username, "Ysolde");
    assert_eq!(snap1.inspected_players.len(), 1);
    assert_eq!(snap1.inspected_players[0].object_id, 456);
    assert_eq!(snap1.inspected_players[0].name, "Ysolde");
    assert!(snap1.inspected_players[0]
        .slots
        .iter()
        .any(|s| s.slot == "mainHand" && s.item_index == 1003));

    // Post-zone HarvestFinished, UpdateFame, TakeSilver on new_id=456 all count normally
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::HarvestFinished {
            user_object_id: 456,
            harvest_object_id: 9001,
            item_id: 4011,
            standard_amount: 3,
            collector_bonus_amount: 1,
            premium_bonus_amount: 1,
        },
        2_200,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::UpdateFame {
            object_id: 456,
            total_player_fame: FixPoint::from_f64(100_000.0),
            fame_with_zone_multiplier: FixPoint::from_f64(1_250.0),
            zone_fame: FixPoint::from_f64(250.0),
            is_premium_bonus: true,
            satchel_fame: FixPoint::from_f64(0.0),
            bonus_factor: 1.0,
        },
        2_250,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::TakeSilver {
            object_id: 456,
            target_entity_id: 9002,
            yield_pre_tax: FixPoint::from_f64(800.0),
            guild_tax: FixPoint::from_f64(80.0),
            cluster_tax: FixPoint::from_f64(0.0),
            is_premium_bonus: false,
        },
        2_300,
    );

    let snap2 = engine.snapshot(2_350);
    assert_eq!(snap2.gathering_totals.ore, 5);
    assert!((snap2.session.fame - 1_250.0).abs() < 0.01);
    assert!((snap2.session.silver - 720.0).abs() < 0.01);
    assert_eq!(snap2.live_session_zones[0].cluster_index, "0203");
    assert_eq!(snap2.live_session_zones[0].gathering_resources, 5);

    // Next zone change where UpdateMoney arrives before NewCharacter also migrates 456 -> 789
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ChangeClusterResponse {
            index: "0205".into(),
            world_map_data_type: "SWAMP".into(),
            island_name: String::new(),
            mists_dungeon_tier: 0,
        },
        3_000,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::UpdateMoney {
            object_id: 789,
            current_player_silver: FixPoint::from_f64(51_000.0),
        },
        3_100,
    );
    assert_eq!(engine.local_player.object_id, 789);
    assert_eq!(engine.snapshot(3_120).inspected_players.len(), 1);
}

#[test]
fn upgrades_weapon_specificity_and_refreshes_catalog_bindings() {
    let mut catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog.clone(), 1_000);
    let my_guid = Guid16([0x55; 16]);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::JoinResponse {
            user_object_id: 10,
            user_guid: my_guid,
            username: "Fighter".into(),
            map_index: "0203".into(),
            main_map_index: "0203".into(),
            guild_name: String::new(),
            alliance_name: String::new(),
            current_focus_points: 0.0,
            max_focus_points: 30_000.0,
            silver: FixPoint::from_f64(0.0),
            gold: FixPoint::from_f64(0.0),
            learning_points: FixPoint::from_f64(0.0),
            reputation: 0.0,
            is_respec_active: false,
        },
        1_050,
    );
    // Before world.json is merged, unknown cluster 0203 falls back to "Zone 0203"
    assert_eq!(
        engine.snapshot(1_060).local_player.current_map_name_fr,
        "Zone 0203"
    );

    // Shared sword Q spell (2101) gives specificity 2 (not overriding with another generic spell)
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ActiveSpellEffectsUpdate {
            causer_id: 10,
            spell_indices: vec![2101],
        },
        1_100,
    );
    // Signature Dual Swords E spell (2104, specificity 3) upgrades main_hand to 1003 (`T8_2H_DUALSWORD@2`)
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ActiveSpellEffectsUpdate {
            causer_id: 10,
            spell_indices: vec![2104],
        },
        1_150,
    );
    // Subsequent shared Q spell (2101, specificity 2) does not downgrade the weapon
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ActiveSpellEffectsUpdate {
            causer_id: 10,
            spell_indices: vec![2101],
        },
        1_200,
    );
    let snap = engine.snapshot(1_250);
    assert_eq!(
        snap.inspected_players[0]
            .slots
            .iter()
            .find(|s| s.slot == "mainHand")
            .map(|s| s.item_index),
        Some(1003)
    );

    // Uncatalogued resource (item 8888) falls back to ITEM_8888 before catalog import
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::HarvestFinished {
            user_object_id: 10,
            harvest_object_id: 7777,
            item_id: 8888,
            standard_amount: 2,
            collector_bonus_amount: 0,
            premium_bonus_amount: 0,
        },
        1_300,
    );
    assert_eq!(
        engine.snapshot(1_320).gathering_log[0].unique_name,
        "ITEM_8888"
    );

    // Now simulate catalog enrichment via ao-bin-dumps + refresh_catalog_bindings()
    catalog
        .merge_ao_bin_dumps_world(r#"[{"Index":"0203","UniqueName":"Willowsigh Marsh"}]"#)
        .unwrap();
    catalog
        .merge_ao_bin_dumps_items(
            r#"[{"Index":"8888","UniqueName":"T5_WOOD","LocalizedNames":{"FR-FR":"Bûches de pin","EN-US":"Pine Logs"}}]"#,
        )
        .unwrap();
    engine.catalog = catalog;
    engine.refresh_catalog_bindings();

    let healed = engine.snapshot(1_400);
    assert_eq!(healed.local_player.current_map_name_fr, "Willowsigh Marsh");
    assert_eq!(healed.live_session_zones[0].name_fr, "Willowsigh Marsh");
    assert_eq!(healed.gathering_log[0].unique_name, "T5_WOOD");
    assert_eq!(healed.gathering_log[0].name_fr, "Bûches de pin");
    assert_eq!(healed.gathering_log[0].resource_kind, "wood");
    assert_eq!(healed.gathering_totals.wood, 2);
}

#[test]
fn records_scaled_silver_loot_without_ground_item_collision() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000);
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::PartyPlayerJoined {
            party_object_id: 900,
            user_guid: Guid16([0x21; 16]),
            username: "Ysolde".into(),
        },
        1_050,
    );

    // Discovered item shares object_id=500 with a later Silver pickup
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::NewDiscoveredItem {
            object_id: 500,
            item_id: 1003,
            quantity: 1,
            quality_level: 2,
        },
        1_100,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::OtherGrabbedLoot {
            object_id: 500,
            looted_from_name: "@MOB".into(),
            looted_by_name: "Ysolde".into(),
            is_silver: true,
            item_index: 0,
            quantity: 325,
        },
        1_200,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::OtherGrabbedLoot {
            object_id: 501,
            looted_from_name: "@MOB".into(),
            looted_by_name: "Ysolde".into(),
            is_silver: true,
            item_index: 0,
            quantity: 358,
        },
        1_300,
    );
    // An actual item with colliding quantity=325 and index=0 -> resolves to discovered_items[500] (1003) and is NOT deduped against Silver!
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::OtherGrabbedLoot {
            object_id: 500,
            looted_from_name: "@MOB".into(),
            looted_by_name: "Ysolde".into(),
            is_silver: false,
            item_index: 0,
            quantity: 325,
        },
        1_400,
    );

    let snap = engine.snapshot(1_500);
    assert_eq!(snap.loot_log.len(), 3);
    assert_eq!(snap.loot_log[0].item_index, 1003);
    assert!(!snap.loot_log[0].is_silver);
    assert_eq!(snap.loot_log[1].unique_name, "SILVER");
    assert_eq!(snap.loot_log[1].quantity, 358);
    assert!(snap.loot_log[1].is_silver);
    assert_eq!(snap.loot_log[2].unique_name, "SILVER");
    assert_eq!(snap.loot_log[2].quantity, 325);
    assert!(snap.loot_log[2].is_silver);
}

#[test]
fn archives_rich_session_details_and_deserializes_legacy_archives() {
    let catalog = Catalog::from_json_str(EMBEDDED).unwrap();
    let mut engine = AnalyzerEngine::new(catalog, 1_000);
    let my_guid = Guid16([0x77; 16]);

    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::JoinResponse {
            user_object_id: 10,
            user_guid: my_guid,
            username: "Explorer".into(),
            map_index: "0200".into(),
            main_map_index: "0200".into(),
            guild_name: "Instinct".into(),
            alliance_name: String::new(),
            current_focus_points: 5_000.0,
            max_focus_points: 30_000.0,
            silver: FixPoint::from_f64(10_000.0),
            gold: FixPoint::from_f64(0.0),
            learning_points: FixPoint::from_f64(0.0),
            reputation: 0.0,
            is_respec_active: false,
        },
        1_100,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::ChangeClusterResponse {
            index: "@MISTS@500".into(),
            world_map_data_type: "T7_MISTS_DEFAULT".into(),
            island_name: String::new(),
            mists_dungeon_tier: 7,
        },
        2_000,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::HealthUpdate(HealthTick {
            affected_object_id: 9000,
            timestamp: 2_500,
            health_change: -1_200.0,
            new_health_value: 800.0,
            effect_type: EffectType::Physical,
            effect_origin: EffectOrigin::Direct,
            causer_id: 10,
            causing_spell_index: 2104,
        }),
        2_500,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::HarvestFinished {
            user_object_id: 10,
            harvest_object_id: 9001,
            item_id: 4011,
            standard_amount: 4,
            collector_bonus_amount: 1,
            premium_bonus_amount: 1,
        },
        2_600,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::OtherGrabbedLoot {
            object_id: 9002,
            looted_from_name: "Boss".into(),
            looted_by_name: "Explorer".into(),
            is_silver: true,
            item_index: 0,
            quantity: 450,
        },
        2_700,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::UpdateCurrency {
            city_faction: CityFaction::Thetford,
            gained_faction_coins: FixPoint::from_f64(150.0),
            faction_rank_points: FixPoint::from_f64(25.0),
            premium_bonus: FixPoint::from_f64(0.0),
            total_player_faction_points: FixPoint::from_f64(1_000.0),
        },
        2_800,
    );
    engine.ingest_telemetry_event(
        AlbionTelemetryEvent::TradeFinished {
            player1_silver: FixPoint::from_f64(5_000.0),
            player2_silver: FixPoint::from_f64(0.0),
            sales_tax: FixPoint::from_f64(125.0),
            item_count: 2,
        },
        2_900,
    );

    let snap = engine.snapshot(3_000);
    assert_eq!(snap.live_session_zones.len(), 2);
    assert_eq!(snap.live_session_combat_players.len(), 1);
    assert_eq!(snap.live_session_dungeons.len(), 1);
    assert_eq!(snap.live_session_gathering_totals.ore, 6);
    assert_eq!(snap.live_session_loot_log.len(), 1);
    assert_eq!(snap.live_session_trades.len(), 1);

    let archived = engine
        .archive_session(Some("Session Brumes".into()), 4_000)
        .expect("session should archive");
    assert_eq!(archived.label, "Session Brumes");
    assert_eq!(archived.zones.len(), 2);
    assert_eq!(archived.combat_players.len(), 1);
    assert_eq!(archived.combat_players[0].spells.len(), 1);
    assert_eq!(archived.dungeons.len(), 1);
    assert!(!archived.dungeons[0].is_active);
    assert_eq!(archived.gathering_totals.ore, 6);
    assert_eq!(archived.gathering_log.len(), 1);
    assert_eq!(archived.loot_log.len(), 1);
    assert_eq!(archived.trades.len(), 1);
    assert!(archived
        .factions
        .iter()
        .any(|f| f.city == "Thetford" && (f.coins - 150.0).abs() < 0.01));

    // Legacy archive JSON (missing extended detail fields) must deserialize cleanly
    let legacy_json = r#"{
        "id":"sess-legacy",
        "label":"Ancienne session",
        "startedAtMs":1000,
        "endedAtMs":2000,
        "durationSeconds":600.0,
        "mapNameFr":"Thetford",
        "fame":12000.0,
        "famePerHour":72000.0,
        "silver":5000.0,
        "silverPerHour":30000.0,
        "respecPoints":100.0,
        "might":0.0,
        "favor":0.0,
        "kills":1,
        "deaths":0
    }"#;
    let legacy: ArchivedSession = serde_json::from_str(legacy_json).unwrap();
    assert_eq!(legacy.label, "Ancienne session");
    assert!(legacy.zones.is_empty());
    assert!(legacy.combat_players.is_empty());
    assert!(legacy.gathering_log.is_empty());
}

impl AnalyzerEngine {
    /// Encodes a fight, a dungeon, harvests and loot into Photon datagrams (CRC and fragments
    /// included) and feeds them through [`Self::ingest_udp_payload`].
    fn run_wire_simulation_scenario(&mut self, base_ms: u64) -> usize {
        let g_self = Guid16([0x10; 16]);
        let g_healer = Guid16([0x20; 16]);
        let g_bow = Guid16([0x30; 16]);
        let g_tank = Guid16([0x40; 16]);
        let g_curse = Guid16([0x50; 16]);

        // 1. Fragmented JoinResponse packet
        let join_msg = encode_telemetry_event_to_photon(&AlbionTelemetryEvent::JoinResponse {
            user_object_id: 101,
            user_guid: g_self,
            username: "Aurelia".into(),
            map_index: "3005".into(),
            main_map_index: "3005".into(),
            guild_name: "Aegis".into(),
            alliance_name: "VANGUARD".into(),
            current_focus_points: 26_450.0,
            max_focus_points: 30_000.0,
            silver: FixPoint::from_f64(28_450_000.0),
            gold: FixPoint::from_f64(4_500.0),
            learning_points: FixPoint::from_f64(1_120.0),
            reputation: 15_400.0,
            is_respec_active: true,
        });
        let join_frags = build_photon_fragmented_packets(&join_msg, 64, 1, true);
        let mut total_events = 0usize;
        for frag in &join_frags {
            total_events += self.ingest_udp_payload(frag, base_ms);
        }

        // 2. Party + Character discovery + Dungeon entry
        let setup_events = [
            AlbionTelemetryEvent::PartyJoined {
                party_object_id: 900,
                members: vec![
                    (g_self, "Aurelia".into()),
                    (g_healer, "Seraphina".into()),
                    (g_bow, "Kaelen".into()),
                    (g_tank, "Thorne".into()),
                    (g_curse, "Vesper".into()),
                ],
            },
            AlbionTelemetryEvent::NewCharacter {
                object_id: 101,
                name: "Aurelia".into(),
                guid: g_self,
                guild_name: "Aegis".into(),
                equipment: CharacterEquipment {
                    main_hand: 1031, // Blazing Staff T8.2
                    off_hand: 0,
                    head: 1202,
                    chest: 1302,
                    shoes: 1402,
                    bag: 1501,
                    cape: 1600,
                    mount: 1700,
                    potion: 1801,
                    buff_food: 1901,
                },
            },
            AlbionTelemetryEvent::NewCharacter {
                object_id: 102,
                name: "Seraphina".into(),
                guid: g_healer,
                guild_name: "Aegis".into(),
                equipment: CharacterEquipment {
                    main_hand: 1061, // Hallowfall T8.2
                    off_hand: 1101,  // Mistcaller T8.2
                    head: 1202,
                    chest: 1302,
                    shoes: 1402,
                    bag: 1500,
                    cape: 1602,
                    mount: 1700,
                    potion: 1800,
                    buff_food: 1901,
                },
            },
            AlbionTelemetryEvent::NewCharacter {
                object_id: 103,
                name: "Kaelen".into(),
                guid: g_bow,
                guild_name: "Aegis".into(),
                equipment: CharacterEquipment {
                    main_hand: 1022, // Mistpiercer T8.2
                    off_hand: 0,
                    head: 1201,
                    chest: 1301,
                    shoes: 1401,
                    bag: 1500,
                    cape: 1600,
                    mount: 1701,
                    potion: 1801,
                    buff_food: 1900,
                },
            },
            AlbionTelemetryEvent::NewCharacter {
                object_id: 104,
                name: "Thorne".into(),
                guid: g_tank,
                guild_name: "Aegis".into(),
                equipment: CharacterEquipment {
                    main_hand: 1090, // Heavy Mace T8.1
                    off_hand: 0,
                    head: 1200,
                    chest: 1300,
                    shoes: 1400,
                    bag: 1500,
                    cape: 1601,
                    mount: 1700,
                    potion: 1800,
                    buff_food: 1900,
                },
            },
            AlbionTelemetryEvent::NewCharacter {
                object_id: 105,
                name: "Vesper".into(),
                guid: g_curse,
                guild_name: "Aegis".into(),
                equipment: CharacterEquipment {
                    main_hand: 0, // Will be inferred from Shadowcaller spell 2604!
                    off_hand: 1102,
                    head: 1201,
                    chest: 1301,
                    shoes: 1402,
                    bag: 1500,
                    cape: 1600,
                    mount: 1700,
                    potion: 1801,
                    buff_food: 1900,
                },
            },
            AlbionTelemetryEvent::ChangeClusterResponse {
                index: "MISTS_DUO_T8".into(),
                world_map_data_type: "mists".into(),
                island_name: String::new(),
                mists_dungeon_tier: 8,
            },
        ];
        let setup_msgs: Vec<_> = setup_events
            .iter()
            .map(encode_telemetry_event_to_photon)
            .collect();
        let pkt = build_photon_udp_packet(&setup_msgs, true, false, 20);
        total_events += self.ingest_udp_payload(&pkt, base_ms + 1_000);

        // 3. Combat rotation across 18 seconds
        let combat_steps: Vec<(u64, AlbionTelemetryEvent)> = vec![
            (
                base_ms + 2_000,
                AlbionTelemetryEvent::InCombatStateUpdate {
                    object_id: 101,
                    in_active_combat: true,
                    in_passive_combat: true,
                },
            ),
            (
                base_ms + 2_200,
                AlbionTelemetryEvent::ActiveSpellEffectsUpdate {
                    causer_id: 105,
                    spell_indices: vec![2604], // Infers Shadowcaller T8.2 on Vesper
                },
            ),
            (
                base_ms + 3_000,
                AlbionTelemetryEvent::HealthUpdates {
                    ticks: vec![
                        HealthTick {
                            affected_object_id: 5001,
                            timestamp: 1,
                            health_change: -1_840.0,
                            new_health_value: 8_160.0,
                            effect_type: EffectType::Magic,
                            effect_origin: EffectOrigin::Direct,
                            causer_id: 101,
                            causing_spell_index: 2404, // Flame Tornado
                        },
                        HealthTick {
                            affected_object_id: 5001,
                            timestamp: 2,
                            health_change: -920.0,
                            new_health_value: 7_240.0,
                            effect_type: EffectType::Magic,
                            effect_origin: EffectOrigin::OverTime,
                            causer_id: 101,
                            causing_spell_index: 2401, // Fire Bolt
                        },
                        HealthTick {
                            affected_object_id: 5001,
                            timestamp: 3,
                            health_change: -2_150.0,
                            new_health_value: 5_090.0,
                            effect_type: EffectType::Physical,
                            effect_origin: EffectOrigin::Direct,
                            causer_id: 103,
                            causing_spell_index: 2305, // Mistpiercer beam
                        },
                    ],
                },
            ),
            (
                base_ms + 6_500,
                AlbionTelemetryEvent::HealthUpdates {
                    ticks: vec![
                        HealthTick {
                            affected_object_id: 104,
                            timestamp: 4,
                            health_change: -1_420.0,
                            new_health_value: 2_580.0,
                            effect_type: EffectType::Physical,
                            effect_origin: EffectOrigin::Direct,
                            causer_id: 5001,
                            causing_spell_index: 0,
                        },
                        HealthTick {
                            affected_object_id: 104,
                            timestamp: 5,
                            health_change: 980.0,
                            new_health_value: 3_560.0,
                            effect_type: EffectType::Magic,
                            effect_origin: EffectOrigin::Direct,
                            causer_id: 102,
                            causing_spell_index: 2704, // Divine Intervention
                        },
                        HealthTick {
                            affected_object_id: 104,
                            timestamp: 6,
                            health_change: 440.0,
                            new_health_value: 4_000.0,
                            effect_type: EffectType::Magic,
                            effect_origin: EffectOrigin::Direct,
                            causer_id: 102,
                            causing_spell_index: 2701, // Generous Heal
                        },
                        // Next heal on 104 keeps health at 4_000.0 => Overheal!
                        HealthTick {
                            affected_object_id: 104,
                            timestamp: 7,
                            health_change: 520.0,
                            new_health_value: 4_000.0,
                            effect_type: EffectType::Magic,
                            effect_origin: EffectOrigin::Direct,
                            causer_id: 102,
                            causing_spell_index: 2702, // Holy Blessing
                        },
                    ],
                },
            ),
            (
                base_ms + 11_000,
                AlbionTelemetryEvent::HealthUpdates {
                    ticks: vec![
                        HealthTick {
                            affected_object_id: 5001,
                            timestamp: 8,
                            health_change: -1_680.0,
                            new_health_value: 3_410.0,
                            effect_type: EffectType::Magic,
                            effect_origin: EffectOrigin::OverTime,
                            causer_id: 105,
                            causing_spell_index: 2604, // Inner Shadow
                        },
                        HealthTick {
                            affected_object_id: 5001,
                            timestamp: 9,
                            health_change: -780.0,
                            new_health_value: 2_630.0,
                            effect_type: EffectType::Physical,
                            effect_origin: EffectOrigin::Direct,
                            causer_id: 104,
                            causing_spell_index: 3001, // Defensive Slam
                        },
                    ],
                },
            ),
            (
                base_ms + 18_000,
                AlbionTelemetryEvent::HealthUpdate(HealthTick {
                    affected_object_id: 5001,
                    timestamp: 10,
                    health_change: -2_630.0,
                    new_health_value: 0.0,
                    effect_type: EffectType::Magic,
                    effect_origin: EffectOrigin::Direct,
                    causer_id: 101,
                    causing_spell_index: 2403, // Pyroblast
                }),
            ),
            (
                base_ms + 18_100,
                AlbionTelemetryEvent::HealthUpdate(HealthTick {
                    affected_object_id: 101,
                    timestamp: 11,
                    health_change: -640.0,
                    new_health_value: 2_210.0,
                    effect_type: EffectType::Magic,
                    effect_origin: EffectOrigin::Direct,
                    causer_id: 5001,
                    causing_spell_index: 0,
                }),
            ),
            // Session rewards, chests, gathering, loot, market & mail
            (
                base_ms + 18_500,
                AlbionTelemetryEvent::Died {
                    died_player: "Malakor".into(),
                    died_guild: "Crimson".into(),
                    killed_by: "Aurelia".into(),
                    killed_by_guild: "Aegis".into(),
                },
            ),
            (
                base_ms + 19_000,
                AlbionTelemetryEvent::UpdateFame {
                    object_id: 101,
                    total_player_fame: FixPoint::from_f64(82_450_000.0),
                    fame_with_zone_multiplier: FixPoint::from_f64(64_800.0),
                    zone_fame: FixPoint::from_f64(42_000.0),
                    is_premium_bonus: true,
                    satchel_fame: FixPoint::from_f64(14_200.0),
                    bonus_factor: 1.55,
                },
            ),
            (
                base_ms + 19_200,
                AlbionTelemetryEvent::TakeSilver {
                    object_id: 101,
                    target_entity_id: 5001,
                    yield_pre_tax: FixPoint::from_f64(48_500.0),
                    guild_tax: FixPoint::from_f64(2_425.0),
                    cluster_tax: FixPoint::from_f64(1_200.0),
                    is_premium_bonus: true,
                },
            ),
            (
                base_ms + 19_400,
                AlbionTelemetryEvent::UpdateReSpecPoints {
                    current_total_respec_points: FixPoint::from_f64(1_240_000.0),
                    gained_respec_points: FixPoint::from_f64(31_400.0),
                    paid_silver: FixPoint::from_f64(28_260.0),
                },
            ),
            (
                base_ms + 19_600,
                AlbionTelemetryEvent::MightAndFavorReceived {
                    might: FixPoint::from_f64(1_840.0),
                    bonus_might: FixPoint::from_f64(420.0),
                    premium_might: FixPoint::from_f64(610.0),
                    favor: FixPoint::from_f64(920.0),
                    bonus_favor: FixPoint::from_f64(210.0),
                    premium_favor: FixPoint::from_f64(305.0),
                    total_favor: FixPoint::from_f64(14_850.0),
                },
            ),
            (
                base_ms + 19_800,
                AlbionTelemetryEvent::UpdateCurrency {
                    city_faction: CityFaction::Thetford,
                    gained_faction_coins: FixPoint::from_f64(2_450.0),
                    faction_rank_points: FixPoint::from_f64(4_900.0),
                    premium_bonus: FixPoint::from_f64(815.0),
                    total_player_faction_points: FixPoint::from_f64(98_400.0),
                },
            ),
            (
                base_ms + 20_000,
                AlbionTelemetryEvent::LootChestOpened { object_id: 7001 },
            ),
            (
                base_ms + 20_100,
                AlbionTelemetryEvent::MistsWispCageOpened { object_id: 7002 },
            ),
            (
                base_ms + 20_300,
                AlbionTelemetryEvent::NewDiscoveredItem {
                    object_id: 8001,
                    item_id: 1004, // Carving Sword T7.1
                    quantity: 1,
                    quality_level: 3,
                },
            ),
            (
                base_ms + 20_400,
                AlbionTelemetryEvent::OtherGrabbedLoot {
                    object_id: 8001,
                    looted_from_name: "Coffre des Brumes".into(),
                    looted_by_name: "Aurelia".into(),
                    is_silver: false,
                    item_index: 1004,
                    quantity: 1,
                },
            ),
            (
                base_ms + 20_600,
                AlbionTelemetryEvent::HarvestFinished {
                    user_object_id: 101,
                    harvest_object_id: 9001,
                    item_id: 4011, // Meteorite Ore T7.2
                    standard_amount: 4,
                    collector_bonus_amount: 2,
                    premium_bonus_amount: 2,
                },
            ),
            (
                base_ms + 20_800,
                AlbionTelemetryEvent::HarvestFinished {
                    user_object_id: 101,
                    harvest_object_id: 9002,
                    item_id: 4021, // Ghost Hemp T8.1
                    standard_amount: 3,
                    collector_bonus_amount: 1,
                    premium_bonus_amount: 2,
                },
            ),
            (
                base_ms + 21_000,
                AlbionTelemetryEvent::AuctionEntriesResponse {
                    is_requests: false,
                    raw_json_entries: vec![
                        r#"{"Id":901,"UnitPriceSilver":4450000000,"TotalPriceSilver":4450000000,"Amount":1,"ItemTypeId":"T7_2H_CLEAVER_HELL@1","QualityLevel":3}"#.into(),
                        r#"{"Id":902,"UnitPriceSilver":14800000000,"TotalPriceSilver":14800000000,"Amount":1,"ItemTypeId":"T8_MAIN_HOLYSTAFF_AVALON@2","QualityLevel":4}"#.into(),
                    ],
                },
            ),
            (
                base_ms + 21_200,
                AlbionTelemetryEvent::ReadMailResponse {
                    mail_id: 501,
                    content: "4450000000|4450000000|1|T7_2H_CLEAVER_HELL@1".into(),
                },
            ),
        ];

        for (seq_idx, (ts, ev)) in combat_steps.into_iter().enumerate() {
            let msg = encode_telemetry_event_to_photon(&ev);
            let pkt = build_photon_udp_packet(&[msg], true, seq_idx % 2 == 1, 100 + seq_idx as i32);
            total_events += self.ingest_udp_payload(&pkt, ts);
        }

        total_events
    }
}

#[test]
fn exported_loot_is_never_read_as_a_formula() {
    let mut engine = AnalyzerEngine::new(Catalog::from_json_str(EMBEDDED).unwrap(), 0);
    engine.loot_log.push(LootLogEntry {
        looted_by: "=1+1".into(),
        looted_from: "@MOB_KEEPER".into(),
        unique_name: "T4_\"BAG\"".into(),
        name_fr: "Sac, \"grand\"".into(),
        id: 1,
        timestamp_ms: 0,
        item_index: 1,
        name_en: String::new(),
        quantity: 1,
        is_silver: false,
    });
    let csv = engine.export_loot_csv();
    assert_eq!(
        csv.lines().nth(1).unwrap(),
        r#"0,"'=1+1","'@MOB_KEEPER","T4_""BAG""","Sac, ""grand""",1"#
    );
}
