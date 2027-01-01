//! State machine fed by the decoded events: it owns everything the interface shows.

use crate::catalog::Catalog;
use crate::events::{
    decode_photon_message, AlbionTelemetryEvent, CharacterEquipment, CityFaction, HealthTick,
};
use crate::photon::PhotonParser;
use crate::protocol16::{FixPoint, Guid16};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};

mod combat;
mod history;
mod items;
mod model;
mod players;
#[cfg(test)]
mod tests;
mod zones;

pub use model::*;

const MAX_LOOT_LOG: usize = 250;
const MAX_GATHERING_LOG: usize = 200;
const MAX_DUNGEON_RUNS: usize = 60;
const MAX_MARKET_ENTRIES: usize = 150;
const MAX_SNAPSHOTS: usize = 30;
const MAX_ARCHIVED_SESSIONS: usize = 30;
const MAX_SESSION_ZONES: usize = 100;
const LOOT_DEDUP_WINDOW_MS: u64 = 2_000;
/// Replaces the name of a looted player who is not in the group.
const OUTSIDE_GROUP: &str = "Hors groupe";

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pickup {
    looted_by: String,
    looted_from: String,
    item_index: i32,
    quantity: i32,
    is_silver: bool,
}

#[derive(Debug, Clone, Default)]
struct InternalSpellAccum {
    ticks: u32,
    damage: i64,
    heal: i64,
    overhealed: i64,
}

#[derive(Debug, Clone)]
struct InternalEntity {
    object_id: i64,
    guid: Guid16,
    name: String,
    guild_name: String,
    is_party: bool,
    is_self: bool,
    equipment: CharacterEquipment,
    weapon_specificity: u8,
    damage: i64,
    heal: i64,
    overhealed: i64,
    taken_damage: i64,
    first_combat_ms: Option<u64>,
    last_combat_ms: Option<u64>,
    spells: BTreeMap<i32, InternalSpellAccum>,
}

#[derive(Debug, Clone)]
struct DiscoveredItem {
    item_id: i32,
    quantity: i32,
}

/// Single-owner telemetry analyzer state machine.
pub struct AnalyzerEngine {
    pub catalog: Catalog,
    pub photon: PhotonParser,
    session_start_ms: u64,
    last_now_ms: u64,
    combat_start_ms: Option<u64>,
    combat_end_ms: Option<u64>,
    last_auto_snapshot_combat_ms: Option<u64>,
    dirty_history: bool,
    datagrams_seen: u64,
    pub telemetry_events_processed: u64,

    local_player: LocalPlayerProfile,
    local_player_guid: Guid16,
    awaiting_cluster_respawn: bool,
    entities: BTreeMap<i64, InternalEntity>,
    guid_to_object_id: HashMap<Guid16, i64>,
    party_guids: HashMap<Guid16, String>,
    pending_equipment: HashMap<i64, (CharacterEquipment, Vec<i32>, u64)>,
    last_known_equipment: HashMap<Guid16, (CharacterEquipment, u8)>,
    last_player_health: HashMap<i64, f64>,
    discovered_items: HashMap<i64, DiscoveredItem>,
    opened_chests: HashSet<i64>,
    opened_caged_wisps: HashSet<i64>,

    snapshots: Vec<MeterSnapshot>,
    session: SessionStats,
    archived_sessions: Vec<ArchivedSession>,
    faction_map: BTreeMap<CityFaction, (f64, f64, f64)>,
    dungeons: Vec<DungeonRun>,
    gathering_totals: GatheringTotals,
    gathering_log: Vec<GatheringEntry>,
    loot_log: Vec<LootLogEntry>,
    market_orders: Vec<MarketOrderEntry>,
    mail_notifications: Vec<MailNotificationEntry>,
    trades: Vec<TradeLogEntry>,

    live_session_zones: Vec<SessionZoneSummary>,
    live_session_combat: BTreeMap<String, InternalEntity>,
    live_session_dungeons: Vec<DungeonRun>,
    live_session_gathering_totals: GatheringTotals,
    live_session_gathering_log: Vec<GatheringEntry>,
    live_session_loot_log: Vec<LootLogEntry>,
    live_session_trades: Vec<TradeLogEntry>,
    recent_pickups: Vec<(u64, Pickup)>,
    next_seq_id: u64,
}

impl AnalyzerEngine {
    pub fn new(catalog: Catalog, now_ms: u64) -> Self {
        let mut faction_map = BTreeMap::new();
        for city in [
            CityFaction::Martlock,
            CityFaction::Lymhurst,
            CityFaction::Bridgewatch,
            CityFaction::FortSterling,
            CityFaction::Thetford,
            CityFaction::Caerleon,
        ] {
            faction_map.insert(city, (0.0, 0.0, 0.0));
        }

        Self {
            catalog,
            photon: PhotonParser::new(),
            session_start_ms: now_ms,
            last_now_ms: now_ms,
            combat_start_ms: None,
            combat_end_ms: None,
            last_auto_snapshot_combat_ms: None,
            dirty_history: false,
            datagrams_seen: 0,
            telemetry_events_processed: 0,
            local_player: LocalPlayerProfile {
                object_id: 0,
                username: "En attente de connexion…".into(),
                guild_name: String::new(),
                alliance_name: String::new(),
                current_map_index: String::new(),
                current_map_name_fr: "En attente…".into(),
                silver: 0.0,
                gold: 0.0,
                focus_points: 0.0,
                max_focus_points: 30_000.0,
                learning_points: 0.0,
                reputation: 0.0,
                is_respec_active: false,
                in_combat: false,
            },
            local_player_guid: Guid16::default(),
            awaiting_cluster_respawn: false,
            entities: BTreeMap::new(),
            guid_to_object_id: HashMap::new(),
            party_guids: HashMap::new(),
            pending_equipment: HashMap::new(),
            last_known_equipment: HashMap::new(),
            last_player_health: HashMap::new(),
            discovered_items: HashMap::new(),
            opened_chests: HashSet::new(),
            opened_caged_wisps: HashSet::new(),
            snapshots: Vec::new(),
            session: SessionStats {
                elapsed_seconds: 0.0,
                fame: 0.0,
                fame_per_hour: 0.0,
                zone_fame: 0.0,
                satchel_fame: 0.0,
                silver: 0.0,
                silver_per_hour: 0.0,
                guild_tax_paid: 0.0,
                cluster_tax_paid: 0.0,
                respec_points: 0.0,
                respec_per_hour: 0.0,
                respec_paid_silver: 0.0,
                might: 0.0,
                might_per_hour: 0.0,
                favor: 0.0,
                favor_per_hour: 0.0,
                season_points: 0,
                repair_costs: 0.0,
                kills: 0,
                deaths: 0,
                factions: Vec::new(),
            },
            archived_sessions: Vec::new(),
            faction_map,
            dungeons: Vec::new(),
            gathering_totals: GatheringTotals::default(),
            gathering_log: Vec::new(),
            loot_log: Vec::new(),
            market_orders: Vec::new(),
            mail_notifications: Vec::new(),
            trades: Vec::new(),
            live_session_zones: Vec::new(),
            live_session_combat: BTreeMap::new(),
            live_session_dungeons: Vec::new(),
            live_session_gathering_totals: GatheringTotals::default(),
            live_session_gathering_log: Vec::new(),
            live_session_loot_log: Vec::new(),
            live_session_trades: Vec::new(),
            recent_pickups: Vec::new(),
            next_seq_id: 1,
        }
    }

    /// Returns `true` and clears the dirty flag if persisted history changed since the last flush.
    pub fn take_dirty_history(&mut self) -> bool {
        std::mem::replace(&mut self.dirty_history, false)
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_seq_id;
        self.next_seq_id += 1;
        id
    }

    /// Parses a raw Photon UDP datagram payload and dispatches all decoded Albion events.
    pub fn ingest_udp_payload(&mut self, payload: &[u8], now_ms: u64) -> usize {
        self.last_now_ms = self.last_now_ms.max(now_ms);
        self.datagrams_seen += 1;
        let messages = self.photon.parse_udp_payload(payload);
        let mut decoded_count = 0usize;
        for msg in &messages {
            if let Some(ev) = decode_photon_message(msg) {
                self.ingest_telemetry_event(ev, now_ms);
                decoded_count += 1;
            }
        }
        decoded_count
    }

    /// Processes a single [`AlbionTelemetryEvent`] and updates all tracking subsystems.
    pub fn ingest_telemetry_event(&mut self, event: AlbionTelemetryEvent, now_ms: u64) {
        self.last_now_ms = self.last_now_ms.max(now_ms);
        self.telemetry_events_processed += 1;

        match event {
            AlbionTelemetryEvent::JoinResponse {
                user_object_id,
                user_guid,
                username,
                map_index,
                main_map_index: _,
                guild_name,
                alliance_name,
                current_focus_points,
                max_focus_points,
                silver,
                gold,
                learning_points,
                reputation,
                is_respec_active,
            } => {
                let (map_name_fr, map_name_en, map_kind, map_tier, _) =
                    self.resolve_cluster_metadata(&map_index, "", "", 0);

                let prev_id = self
                    .guid_to_object_id
                    .get(&user_guid)
                    .copied()
                    .filter(|&id| id != 0 && user_guid != Guid16::default())
                    .unwrap_or(self.local_player.object_id);
                if prev_id != 0 && prev_id != user_object_id {
                    self.migrate_entity_id(prev_id, user_object_id);
                }
                self.deduplicate_self_and_guid(user_object_id, user_guid);
                self.awaiting_cluster_respawn = false;

                if user_guid != Guid16::default() {
                    if self.local_player_guid != user_guid {
                        // Another character logged in: the previous one's group is not theirs.
                        self.leave_party();
                    }
                    self.local_player_guid = user_guid;
                }
                let final_username = if !Self::is_placeholder_player_name(&username) {
                    username
                } else if !Self::is_placeholder_player_name(&self.local_player.username) {
                    self.local_player.username.clone()
                } else {
                    format!("Joueur #{user_object_id}")
                };

                self.local_player = LocalPlayerProfile {
                    object_id: user_object_id,
                    username: final_username.clone(),
                    guild_name: guild_name.clone(),
                    alliance_name,
                    current_map_index: map_index.clone(),
                    current_map_name_fr: map_name_fr.clone(),
                    silver: silver.as_f64(),
                    gold: gold.as_f64(),
                    focus_points: current_focus_points,
                    max_focus_points,
                    learning_points: learning_points.as_f64(),
                    reputation,
                    is_respec_active,
                    in_combat: false,
                };

                if user_guid != Guid16::default() {
                    self.party_guids.insert(user_guid, final_username.clone());
                    self.guid_to_object_id.insert(user_guid, user_object_id);
                }

                let cached_equip = if user_guid != Guid16::default() {
                    self.last_known_equipment.get(&user_guid).cloned()
                } else {
                    None
                };
                let pending = self.take_valid_pending_equipment(user_object_id, now_ms);

                let ent = self.ensure_entity(user_object_id);
                if user_guid != Guid16::default() {
                    ent.guid = user_guid;
                }
                ent.name = final_username;
                if !guild_name.is_empty() {
                    ent.guild_name = guild_name;
                }
                ent.is_party = true;
                ent.is_self = true;
                if ent.equipment == CharacterEquipment::default() {
                    if let Some((equip, spec)) = cached_equip {
                        ent.equipment = equip;
                        ent.weapon_specificity = spec;
                    }
                }
                if let Some((p_equip, p_spells)) = pending {
                    self.apply_pending_to_entity(user_object_id, p_equip, p_spells);
                }
                self.sync_live_combat_entity(user_object_id);
                if !map_index.trim().is_empty() {
                    self.record_live_zone(
                        &map_index,
                        &map_name_fr,
                        &map_name_en,
                        &map_kind,
                        map_tier,
                        now_ms,
                        true,
                    );
                }
            }
            AlbionTelemetryEvent::NewCharacter {
                object_id,
                name,
                guid,
                guild_name,
                equipment,
            } => {
                self.release_reused_object_id(object_id, guid);
                let matches_self_guid = guid != Guid16::default() && guid == self.local_player_guid;
                let matches_self_id =
                    self.local_player.object_id != 0 && object_id == self.local_player.object_id;
                let matches_self_respawn_name = self.awaiting_cluster_respawn
                    && !Self::is_placeholder_player_name(&name)
                    && !Self::is_placeholder_player_name(&self.local_player.username)
                    && name.eq_ignore_ascii_case(&self.local_player.username);
                let is_self = matches_self_guid || matches_self_id || matches_self_respawn_name;

                if is_self {
                    let old_self_id = self.local_player.object_id;
                    if old_self_id != 0 && old_self_id != object_id {
                        self.migrate_entity_id(old_self_id, object_id);
                    }
                    self.local_player.object_id = object_id;
                    let self_guid = if guid != Guid16::default() {
                        self.local_player_guid = guid;
                        guid
                    } else {
                        self.local_player_guid
                    };
                    self.deduplicate_self_and_guid(object_id, self_guid);
                    self.awaiting_cluster_respawn = false;
                } else if guid != Guid16::default() && self.party_guids.contains_key(&guid) {
                    if let Some(&old_id) = self.guid_to_object_id.get(&guid) {
                        if old_id != 0 && old_id != object_id {
                            self.migrate_entity_id(old_id, object_id);
                        }
                    }
                }

                if guid != Guid16::default() {
                    self.guid_to_object_id.insert(guid, object_id);
                }

                let is_party =
                    is_self || (guid != Guid16::default() && self.party_guids.contains_key(&guid));

                let mut resolved_name = if !Self::is_placeholder_player_name(&name) {
                    Some(name.clone())
                } else {
                    None
                };
                if resolved_name.is_none() && guid != Guid16::default() {
                    if let Some(known) = self.party_guids.get(&guid) {
                        if !Self::is_placeholder_player_name(known) {
                            resolved_name = Some(known.clone());
                        }
                    }
                }

                if is_self {
                    if let Some(ref real_name) = resolved_name {
                        self.local_player.username = real_name.clone();
                        if guid != Guid16::default() {
                            self.party_guids.insert(guid, real_name.clone());
                        }
                    } else if guid != Guid16::default()
                        && !Self::is_placeholder_player_name(&self.local_player.username)
                    {
                        self.party_guids
                            .insert(guid, self.local_player.username.clone());
                    }
                    if !guild_name.is_empty() {
                        self.local_player.guild_name = guild_name.clone();
                    }
                }

                let pending = self.take_valid_pending_equipment(object_id, now_ms);
                let cached_equip = if (is_party || is_self) && guid != Guid16::default() {
                    self.last_known_equipment.get(&guid).cloned()
                } else {
                    None
                };

                let self_username_fallback =
                    if is_self && !Self::is_placeholder_player_name(&self.local_player.username) {
                        Some(self.local_player.username.clone())
                    } else {
                        None
                    };

                {
                    let ent = self.ensure_entity(object_id);
                    if guid != Guid16::default() {
                        ent.guid = guid;
                    }
                    if let Some(real_name) = resolved_name {
                        ent.name = real_name;
                    } else if let Some(fallback_name) = self_username_fallback {
                        ent.name = fallback_name;
                    }
                    if !guild_name.is_empty() {
                        ent.guild_name = guild_name;
                    }
                    ent.is_party = is_party;
                    ent.is_self = is_self;
                    if equipment != CharacterEquipment::default() {
                        let prev_mh = ent.equipment.main_hand;
                        let prev_spec = ent.weapon_specificity;
                        ent.equipment = equipment;
                        if ent.equipment.main_hand > 0 {
                            ent.weapon_specificity = 4;
                        } else if prev_mh > 0 && prev_spec > 0 && prev_spec < 4 {
                            ent.equipment.main_hand = prev_mh;
                            ent.weapon_specificity = prev_spec;
                        } else {
                            ent.weapon_specificity = 0;
                        }
                    } else if ent.equipment == CharacterEquipment::default() {
                        if let Some((equip, spec)) = cached_equip {
                            ent.equipment = equip;
                            ent.weapon_specificity = spec;
                        }
                    }
                }
                if let Some((p_equip, p_spells)) = pending {
                    self.apply_pending_to_entity(object_id, p_equip, p_spells);
                }
                if is_party || is_self {
                    self.remember_entity_equipment(object_id);
                    self.sync_live_combat_entity(object_id);
                }
            }
            AlbionTelemetryEvent::CharacterEquipmentChanged {
                object_id,
                equipment,
                equipped_spells,
            } => {
                if object_id == self.local_player.object_id && object_id != 0 {
                    let _ = self.ensure_entity(object_id);
                }
                if self.entities.contains_key(&object_id) {
                    self.apply_equipment_update_to_entity(object_id, equipment, &equipped_spells);
                } else if object_id != 0 {
                    self.prune_stale_pending_equipment(now_ms);
                    self.pending_equipment
                        .insert(object_id, (equipment, equipped_spells, now_ms));
                }
            }
            AlbionTelemetryEvent::PartyJoined {
                party_object_id: _,
                members,
            } => {
                // The event lists the whole group: whoever is missing from it has left.
                self.leave_party();
                for (guid, username) in members {
                    self.party_guids.insert(guid, username.clone());
                    if let Some(&obj_id) = self.guid_to_object_id.get(&guid) {
                        if let Some(ent) = self.entities.get_mut(&obj_id) {
                            ent.is_party = true;
                            if Self::is_placeholder_player_name(&ent.name)
                                && !Self::is_placeholder_player_name(&username)
                            {
                                ent.name = username;
                            }
                        }
                        self.sync_live_combat_entity(obj_id);
                    }
                }
            }
            AlbionTelemetryEvent::PartyPlayerJoined {
                party_object_id: _,
                user_guid,
                username,
            } => {
                self.party_guids.insert(user_guid, username.clone());
                if let Some(&obj_id) = self.guid_to_object_id.get(&user_guid) {
                    if let Some(ent) = self.entities.get_mut(&obj_id) {
                        ent.is_party = true;
                        if Self::is_placeholder_player_name(&ent.name)
                            && !Self::is_placeholder_player_name(&username)
                        {
                            ent.name = username;
                        }
                    }
                    self.sync_live_combat_entity(obj_id);
                }
            }
            AlbionTelemetryEvent::PartyPlayerLeft {
                party_object_id: _,
                user_guid,
            } => {
                if user_guid != Guid16::default() && user_guid == self.local_player_guid {
                    self.leave_party();
                    return;
                }
                self.party_guids.remove(&user_guid);
                if let Some(&obj_id) = self.guid_to_object_id.get(&user_guid) {
                    if let Some(ent) = self.entities.get_mut(&obj_id) {
                        if !ent.is_self {
                            ent.is_party = false;
                        }
                    }
                }
            }
            AlbionTelemetryEvent::PartyDisbanded { .. } => self.leave_party(),
            AlbionTelemetryEvent::ActiveSpellEffectsUpdate {
                causer_id,
                spell_indices,
            } => {
                // Weapon inference restricted strictly to party/self
                let is_party_or_self = (causer_id == self.local_player.object_id
                    && self.local_player.object_id != 0)
                    || self
                        .entities
                        .get(&causer_id)
                        .map(|e| e.is_party || e.is_self)
                        .unwrap_or(false);
                if is_party_or_self {
                    if let Some((weapon, spec)) =
                        self.catalog.infer_best_weapon_from_spells(&spell_indices)
                    {
                        let weapon_idx = weapon.index;
                        let ent = self.ensure_entity(causer_id);
                        if ent.weapon_specificity < 4 && spec > ent.weapon_specificity {
                            ent.equipment.main_hand = weapon_idx;
                            ent.weapon_specificity = spec;
                        }
                        self.remember_entity_equipment(causer_id);
                        self.sync_live_combat_entity(causer_id);
                    }
                }
            }
            AlbionTelemetryEvent::InCombatStateUpdate {
                object_id,
                in_active_combat,
                in_passive_combat,
            } => {
                if object_id != 0 && object_id == self.local_player.object_id {
                    let was_in_combat = self.local_player.in_combat;
                    let now_in_combat = in_active_combat || in_passive_combat;
                    self.local_player.in_combat = now_in_combat;
                    if was_in_combat && !now_in_combat {
                        self.maybe_auto_snapshot_combat(now_ms);
                    }
                }
            }
            AlbionTelemetryEvent::HealthUpdate(tick) => {
                self.process_health_tick(&tick, now_ms);
            }
            AlbionTelemetryEvent::HealthUpdates { ticks } => {
                for tick in &ticks {
                    self.process_health_tick(tick, now_ms);
                }
            }
            AlbionTelemetryEvent::UpdateFame {
                object_id,
                fame_with_zone_multiplier,
                zone_fame,
                satchel_fame,
                ..
            } => {
                if self.is_local_object(object_id) {
                    let gained = fame_with_zone_multiplier.as_f64().max(0.0);
                    self.session.fame += gained;
                    self.session.zone_fame += zone_fame.as_f64().max(0.0);
                    self.session.satchel_fame += satchel_fame.as_f64().max(0.0);
                    if let Some(run) = self.dungeons.first_mut().filter(|d| d.is_active) {
                        run.fame += gained;
                    }
                    if let Some(run) = self
                        .live_session_dungeons
                        .first_mut()
                        .filter(|d| d.is_active)
                    {
                        run.fame += gained;
                    }
                    if let Some(zone) = self.ensure_live_zone(now_ms) {
                        zone.fame += gained;
                    }
                }
            }
            AlbionTelemetryEvent::TakeSilver {
                object_id,
                yield_pre_tax,
                guild_tax,
                cluster_tax,
                ..
            } => {
                if self.is_local_object(object_id) {
                    let pre = yield_pre_tax.as_f64().max(0.0);
                    let g_tax = guild_tax.as_f64().max(0.0);
                    let c_tax = cluster_tax.as_f64().max(0.0);
                    let net = (pre - g_tax - c_tax).max(0.0);
                    self.session.silver += net;
                    self.session.guild_tax_paid += g_tax;
                    self.session.cluster_tax_paid += c_tax;
                    if let Some(run) = self.dungeons.first_mut().filter(|d| d.is_active) {
                        run.silver += net;
                    }
                    if let Some(run) = self
                        .live_session_dungeons
                        .first_mut()
                        .filter(|d| d.is_active)
                    {
                        run.silver += net;
                    }
                    if let Some(zone) = self.ensure_live_zone(now_ms) {
                        zone.silver += net;
                    }
                }
            }
            AlbionTelemetryEvent::UpdateMoney {
                object_id,
                current_player_silver,
            } => {
                // The server only sends a wallet to its owner, unlike fame, silver, harvest or
                // combat events, which also arrive for the players nearby.
                if object_id != 0
                    && (self.local_player.object_id == 0
                        || (self.awaiting_cluster_respawn
                            && object_id != self.local_player.object_id))
                {
                    self.migrate_local_player_id(object_id);
                }
                if self.is_local_object(object_id) {
                    self.local_player.silver = current_player_silver.as_f64();
                }
            }
            AlbionTelemetryEvent::UpdateReSpecPoints {
                gained_respec_points,
                paid_silver,
                ..
            } => {
                let gained = gained_respec_points.as_f64().max(0.0);
                self.session.respec_points += gained;
                self.session.respec_paid_silver += paid_silver.as_f64().max(0.0);
                if let Some(run) = self.dungeons.first_mut().filter(|d| d.is_active) {
                    run.respec += gained;
                }
                if let Some(run) = self
                    .live_session_dungeons
                    .first_mut()
                    .filter(|d| d.is_active)
                {
                    run.respec += gained;
                }
            }
            AlbionTelemetryEvent::MightAndFavorReceived { might, favor, .. } => {
                let m = might.as_f64().max(0.0);
                let f = favor.as_f64().max(0.0);
                self.session.might += m;
                self.session.favor += f;
                if let Some(run) = self.dungeons.first_mut().filter(|d| d.is_active) {
                    run.might += m;
                    run.favor += f;
                }
                if let Some(run) = self
                    .live_session_dungeons
                    .first_mut()
                    .filter(|d| d.is_active)
                {
                    run.might += m;
                    run.favor += f;
                }
            }
            AlbionTelemetryEvent::UpdateCurrency {
                city_faction,
                gained_faction_coins,
                faction_rank_points,
                ..
            } => {
                if city_faction != CityFaction::Unknown {
                    let entry = self
                        .faction_map
                        .entry(city_faction)
                        .or_insert((0.0, 0.0, 0.0));
                    entry.0 += gained_faction_coins.as_f64().max(0.0);
                    entry.1 += faction_rank_points.as_f64().max(0.0);
                }
            }
            AlbionTelemetryEvent::UpdateFactionStanding {
                city_faction,
                gained_flag_points,
                ..
            } => {
                if city_faction != CityFaction::Unknown {
                    let entry = self
                        .faction_map
                        .entry(city_faction)
                        .or_insert((0.0, 0.0, 0.0));
                    entry.2 += gained_flag_points.as_f64().max(0.0);
                }
            }
            AlbionTelemetryEvent::ReceivedGvgSeasonPoints { season_points } => {
                self.session.season_points += season_points;
            }
            AlbionTelemetryEvent::RepairEquipmentRequest { repair_cost, .. } => {
                self.session.repair_costs += repair_cost.as_f64().max(0.0);
            }
            AlbionTelemetryEvent::Died {
                died_player,
                killed_by,
                ..
            } => {
                if !self.local_player.username.is_empty() {
                    if died_player.eq_ignore_ascii_case(&self.local_player.username) {
                        self.session.deaths += 1;
                        if let Some(zone) = self.ensure_live_zone(now_ms) {
                            zone.deaths += 1;
                        }
                    } else if killed_by.eq_ignore_ascii_case(&self.local_player.username) {
                        self.session.kills += 1;
                        if let Some(zone) = self.ensure_live_zone(now_ms) {
                            zone.kills += 1;
                        }
                    }
                }
            }
            AlbionTelemetryEvent::ChangeClusterResponse {
                index,
                world_map_data_type,
                island_name,
                mists_dungeon_tier,
            } => {
                self.handle_cluster_change(
                    &index,
                    &world_map_data_type,
                    &island_name,
                    mists_dungeon_tier,
                    now_ms,
                );
            }
            AlbionTelemetryEvent::LootChestOpened { object_id } => {
                if self.opened_chests.insert(object_id) {
                    if let Some(run) = self.dungeons.first_mut().filter(|d| d.is_active) {
                        run.chests_opened += 1;
                    }
                    if let Some(run) = self
                        .live_session_dungeons
                        .first_mut()
                        .filter(|d| d.is_active)
                    {
                        run.chests_opened += 1;
                    }
                }
            }
            AlbionTelemetryEvent::MistsWispCageOpened { object_id } => {
                if self.opened_caged_wisps.insert(object_id) {
                    if let Some(run) = self.dungeons.first_mut().filter(|d| d.is_active) {
                        run.caged_wisps_opened += 1;
                    }
                    if let Some(run) = self
                        .live_session_dungeons
                        .first_mut()
                        .filter(|d| d.is_active)
                    {
                        run.caged_wisps_opened += 1;
                    }
                }
            }
            AlbionTelemetryEvent::HarvestFinished {
                user_object_id,
                item_id,
                standard_amount,
                collector_bonus_amount,
                premium_bonus_amount,
                ..
            } => {
                if self.is_local_object(user_object_id) {
                    self.handle_harvest(
                        item_id,
                        standard_amount,
                        collector_bonus_amount,
                        premium_bonus_amount,
                        now_ms,
                    );
                }
            }
            AlbionTelemetryEvent::NewDiscoveredItem {
                object_id,
                item_id,
                quantity,
                ..
            } => {
                self.discovered_items
                    .insert(object_id, DiscoveredItem { item_id, quantity });
            }
            AlbionTelemetryEvent::OtherGrabbedLoot {
                object_id,
                looted_from_name,
                looted_by_name,
                is_silver,
                item_index,
                quantity,
            } => {
                if self.is_party_or_self_name(&looted_by_name) {
                    self.handle_loot_grabbed(
                        object_id,
                        looted_from_name,
                        looted_by_name,
                        is_silver,
                        item_index,
                        quantity,
                        now_ms,
                    );
                }
            }
            AlbionTelemetryEvent::AuctionEntriesResponse {
                is_requests,
                raw_json_entries,
            } => {
                self.handle_auction_entries(is_requests, &raw_json_entries);
            }
            AlbionTelemetryEvent::ReadMailResponse { mail_id, content } => {
                self.handle_mail_response(mail_id, &content);
            }
            AlbionTelemetryEvent::TradeFinished {
                player1_silver,
                player2_silver,
                sales_tax,
                item_count,
            } => {
                let id = self.alloc_id();
                let entry = TradeLogEntry {
                    id,
                    timestamp_ms: now_ms,
                    player1_silver: player1_silver.as_f64(),
                    player2_silver: player2_silver.as_f64(),
                    sales_tax: sales_tax.as_f64(),
                    item_count,
                };
                self.trades.insert(0, entry.clone());
                if self.trades.len() > MAX_MARKET_ENTRIES {
                    self.trades.truncate(MAX_MARKET_ENTRIES);
                }
                self.live_session_trades.insert(0, entry);
                if self.live_session_trades.len() > MAX_MARKET_ENTRIES {
                    self.live_session_trades.truncate(MAX_MARKET_ENTRIES);
                }
            }
            AlbionTelemetryEvent::Leave { object_id } => {
                self.last_player_health.remove(&object_id);
                self.discovered_items.remove(&object_id);
                self.pending_equipment.remove(&object_id);
                let non_party_guid = self
                    .entities
                    .get(&object_id)
                    .filter(|e| !e.is_party && !e.is_self)
                    .map(|e| e.guid);
                if let Some(guid) = non_party_guid {
                    self.entities.remove(&object_id);
                    if self.guid_to_object_id.get(&guid) == Some(&object_id) {
                        self.guid_to_object_id.remove(&guid);
                    }
                }
            }
            AlbionTelemetryEvent::NewLoot { .. } => {}
        }
    }

    /// Refreshes cached cluster/item/weapon metadata across already-recorded entities & logs
    /// after the catalog finishes syncing or loading from cache.
    pub fn refresh_catalog_bindings(&mut self) {
        if !self.local_player.current_map_index.trim().is_empty() {
            if let Some(c) = self.catalog.cluster(&self.local_player.current_map_index) {
                if !c.name_fr.is_empty() {
                    self.local_player.current_map_name_fr = c.name_fr.clone();
                }
            }
        }

        for run in self
            .dungeons
            .iter_mut()
            .chain(self.live_session_dungeons.iter_mut())
        {
            if let Some(c) = self.catalog.cluster(&run.cluster_index) {
                if !c.name_fr.is_empty()
                    && (run.name_fr.starts_with("Zone ")
                        || run.name_fr == run.cluster_index
                        || run.name_fr == "Zone inconnue")
                {
                    run.name_fr = c.name_fr.clone();
                    run.name_en = c.name_en.clone();
                    run.kind = c.kind.clone();
                    run.tier = c.tier;
                }
            }
        }

        for zone in self.live_session_zones.iter_mut().chain(
            self.archived_sessions
                .iter_mut()
                .flat_map(|s| s.zones.iter_mut()),
        ) {
            if let Some(c) = self.catalog.cluster(&zone.cluster_index) {
                if !c.name_fr.is_empty()
                    && (zone.name_fr.starts_with("Zone ")
                        || zone.name_fr == zone.cluster_index
                        || zone.name_fr == "Zone inconnue")
                {
                    zone.name_fr = c.name_fr.clone();
                    zone.name_en = c.name_en.clone();
                    zone.kind = c.kind.clone();
                    zone.tier = c.tier;
                }
            }
        }

        Self::refresh_gathering_list(
            &self.catalog,
            &mut self.gathering_log,
            &mut self.gathering_totals,
        );
        Self::refresh_gathering_list(
            &self.catalog,
            &mut self.live_session_gathering_log,
            &mut self.live_session_gathering_totals,
        );

        for l in self
            .loot_log
            .iter_mut()
            .chain(self.live_session_loot_log.iter_mut())
        {
            if !l.is_silver {
                if let Some(item) = self.catalog.item(l.item_index) {
                    l.unique_name = item.unique_name.clone();
                    l.name_fr = item.name_fr.clone();
                    l.name_en = item.name_en.clone();
                }
            }
        }

        for ent in self
            .entities
            .values_mut()
            .chain(self.live_session_combat.values_mut())
        {
            if ent.weapon_specificity < 4 {
                let spell_keys: Vec<i32> = ent.spells.keys().copied().collect();
                if let Some((weapon, spec)) =
                    self.catalog.infer_best_weapon_from_spells(&spell_keys)
                {
                    if spec > ent.weapon_specificity {
                        ent.equipment.main_hand = weapon.index;
                        ent.weapon_specificity = spec;
                    }
                }
            }
        }
    }

    /// Produces a complete, immutable [`AppSnapshot`] for the frontend.
    pub fn snapshot(&self, now_ms: u64) -> AppSnapshot {
        let current_ms = self.last_now_ms.max(now_ms);
        let elapsed_s =
            ((current_ms.saturating_sub(self.session_start_ms)) as f64 / 1000.0).max(1.0);
        let hours = elapsed_s / 3600.0;

        let (
            combat_seconds,
            total_party_damage,
            total_party_heal,
            total_party_taken,
            meter_players,
        ) = self.compute_meter_players();

        let factions = self.build_faction_summaries();

        let session = SessionStats {
            elapsed_seconds: elapsed_s,
            fame: self.session.fame,
            fame_per_hour: self.session.fame / hours,
            zone_fame: self.session.zone_fame,
            satchel_fame: self.session.satchel_fame,
            silver: self.session.silver,
            silver_per_hour: self.session.silver / hours,
            guild_tax_paid: self.session.guild_tax_paid,
            cluster_tax_paid: self.session.cluster_tax_paid,
            respec_points: self.session.respec_points,
            respec_per_hour: self.session.respec_points / hours,
            respec_paid_silver: self.session.respec_paid_silver,
            might: self.session.might,
            might_per_hour: self.session.might / hours,
            favor: self.session.favor,
            favor_per_hour: self.session.favor / hours,
            season_points: self.session.season_points,
            repair_costs: self.session.repair_costs,
            kills: self.session.kills,
            deaths: self.session.deaths,
            factions,
        };

        let mut dungeons = self.dungeons.clone();
        if let Some(active) = dungeons.first_mut().filter(|d| d.is_active) {
            let d_secs =
                ((current_ms.saturating_sub(active.started_at_ms)) as f64 / 1000.0).max(1.0);
            active.duration_seconds = d_secs;
            active.fame_per_hour = active.fame / (d_secs / 3600.0);
        }

        let live_session_zones = self.finalize_live_zones_snapshot(current_ms);
        let mut live_session_dungeons = self.live_session_dungeons.clone();
        if let Some(active) = live_session_dungeons.first_mut().filter(|d| d.is_active) {
            let d_secs =
                ((current_ms.saturating_sub(active.started_at_ms)) as f64 / 1000.0).max(1.0);
            active.duration_seconds = d_secs;
            active.fame_per_hour = active.fame / (d_secs / 3600.0);
        }
        let (_, _, _, _, live_session_combat_players) = self.compute_live_session_combat_players();

        let mut inspected_players = Vec::new();
        for ent in self.entities.values() {
            if !ent.is_party && !ent.is_self {
                continue;
            }
            let slot_defs = [
                ("mainHand", ent.equipment.main_hand),
                ("offHand", ent.equipment.off_hand),
                ("head", ent.equipment.head),
                ("chest", ent.equipment.chest),
                ("shoes", ent.equipment.shoes),
                ("bag", ent.equipment.bag),
                ("cape", ent.equipment.cape),
                ("mount", ent.equipment.mount),
                ("potion", ent.equipment.potion),
                ("food", ent.equipment.buff_food),
            ];
            let mut slots = Vec::new();
            for (slot_name, item_idx) in slot_defs {
                if item_idx <= 0 {
                    continue;
                }
                if let Some(meta) = self.catalog.item(item_idx) {
                    slots.push(EquippedSlotView {
                        slot: slot_name.into(),
                        item_index: item_idx,
                        unique_name: meta.unique_name.clone(),
                        name_fr: meta.name_fr.clone(),
                        name_en: meta.name_en.clone(),
                        tier: meta.tier,
                        enchantment: meta.enchantment,
                    });
                } else {
                    slots.push(EquippedSlotView {
                        slot: slot_name.into(),
                        item_index: item_idx,
                        unique_name: format!("ITEM_{item_idx}"),
                        name_fr: format!("Objet #{item_idx}"),
                        name_en: format!("Item #{item_idx}"),
                        tier: 0,
                        enchantment: 0,
                    });
                }
            }
            inspected_players.push(InspectedPlayer {
                object_id: ent.object_id,
                guid: ent.guid.to_uuid_string(),
                name: ent.name.clone(),
                guild_name: ent.guild_name.clone(),
                is_party_member: ent.is_party,
                is_self: ent.is_self,
                slots,
            });
        }
        inspected_players.sort_by_key(|p| (!p.is_self, p.object_id));

        AppSnapshot {
            catalog_version: self.catalog.version.clone(),
            catalog_item_count: self.catalog.item_count(),
            catalog_spell_count: self.catalog.spell_count(),
            catalog_recipe_count: self.catalog.recipe_count(),
            catalog_cluster_count: self.catalog.cluster_count(),
            catalog_weapon_spell_count: self.catalog.weapon_spell_count(),
            local_player: self.local_player.clone(),
            combat_seconds,
            total_party_damage,
            total_party_heal,
            total_party_taken,
            meter_players,
            snapshots: self.snapshots.iter().map(Into::into).collect(),
            session,
            archived_sessions: self.archived_sessions.iter().map(Into::into).collect(),
            dungeons,
            gathering_totals: self.gathering_totals.clone(),
            gathering_log: self.gathering_log.clone(),
            loot_log: self.loot_log.clone(),
            inspected_players,
            market_orders: self.market_orders.clone(),
            mail_notifications: self.mail_notifications.clone(),
            trades: self.trades.clone(),
            live_session_zones,
            live_session_combat_players,
            live_session_dungeons,
            live_session_gathering_totals: self.live_session_gathering_totals.clone(),
            live_session_gathering_log: self.live_session_gathering_log.clone(),
            live_session_loot_log: self.live_session_loot_log.clone(),
            live_session_trades: self.live_session_trades.clone(),
            network: NetworkDiagnostics {
                datagrams_seen: self.datagrams_seen,
                packets_processed: self.photon.packets_processed,
                commands_processed: self.photon.commands_processed,
                telemetry_events_processed: self.telemetry_events_processed,
                crc_mismatches: self.photon.crc_mismatches,
                pending_fragments: self.photon.pending_fragment_count(),
            },
        }
    }
}
