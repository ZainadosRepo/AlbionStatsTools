//! What the engine returns to the interface and saves to disk.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpellStat {
    pub spell_index: i32,
    pub unique_name: String,
    pub name_fr: String,
    pub name_en: String,
    pub category: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_sprite: Option<String>,
    pub ticks: u32,
    pub damage: i64,
    pub heal: i64,
    pub overhealed: i64,
    pub share_percent: f64,
    pub dps: f64,
    pub hps: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DamageMeterPlayer {
    pub object_id: i64,
    pub guid: String,
    pub name: String,
    pub guild_name: String,
    pub is_self: bool,
    pub weapon_unique_name: String,
    pub weapon_name_fr: String,
    pub weapon_name_en: String,
    pub damage: i64,
    pub heal: i64,
    pub overhealed: i64,
    pub taken_damage: i64,
    pub combat_seconds: f64,
    pub dps: f64,
    pub hps: f64,
    pub overheal_percent: f64,
    pub damage_percentage: f64,
    pub heal_percentage: f64,
    pub taken_damage_percentage: f64,
    pub spells: Vec<SpellStat>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterSnapshot {
    pub id: String,
    pub label: String,
    pub timestamp_ms: u64,
    pub map_name_fr: String,
    pub combat_seconds: f64,
    pub total_damage: i64,
    pub total_heal: i64,
    pub total_taken: i64,
    pub players: Vec<DamageMeterPlayer>,
}

/// A saved fight in the polled state; [`AnalyzerEngine::meter_snapshot`] has the rest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeterSnapshotSummary {
    pub id: String,
    pub label: String,
}

impl From<&MeterSnapshot> for MeterSnapshotSummary {
    fn from(s: &MeterSnapshot) -> Self {
        Self {
            id: s.id.clone(),
            label: s.label.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FactionCitySummary {
    pub city: String,
    pub coins: f64,
    pub rank_points: f64,
    pub flag_points: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionStats {
    pub elapsed_seconds: f64,
    pub fame: f64,
    pub fame_per_hour: f64,
    pub zone_fame: f64,
    pub satchel_fame: f64,
    pub silver: f64,
    pub silver_per_hour: f64,
    pub guild_tax_paid: f64,
    pub cluster_tax_paid: f64,
    pub respec_points: f64,
    pub respec_per_hour: f64,
    pub respec_paid_silver: f64,
    pub might: f64,
    pub might_per_hour: f64,
    pub favor: f64,
    pub favor_per_hour: f64,
    pub season_points: i32,
    pub repair_costs: f64,
    pub kills: u32,
    pub deaths: u32,
    pub factions: Vec<FactionCitySummary>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DungeonRun {
    pub id: u64,
    pub cluster_index: String,
    pub name_fr: String,
    pub name_en: String,
    pub kind: String,
    pub tier: u8,
    pub is_active: bool,
    pub started_at_ms: u64,
    pub duration_seconds: f64,
    pub fame: f64,
    pub fame_per_hour: f64,
    pub silver: f64,
    pub respec: f64,
    pub might: f64,
    pub favor: f64,
    pub chests_opened: u32,
    pub caged_wisps_opened: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatheringEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub item_index: i32,
    pub unique_name: String,
    pub name_fr: String,
    pub name_en: String,
    pub resource_kind: String,
    pub tier: u8,
    pub enchantment: u8,
    pub standard_amount: i32,
    pub collector_bonus: i32,
    pub premium_bonus: i32,
    pub total_amount: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatheringTotals {
    pub total_nodes: u32,
    pub total_resources: i64,
    pub wood: i64,
    pub ore: i64,
    pub fiber: i64,
    pub hide: i64,
    pub rock: i64,
    pub fish: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LootLogEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub looted_by: String,
    pub looted_from: String,
    pub item_index: i32,
    pub unique_name: String,
    pub name_fr: String,
    pub name_en: String,
    pub quantity: i32,
    pub is_silver: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EquippedSlotView {
    pub slot: String,
    pub item_index: i32,
    pub unique_name: String,
    pub name_fr: String,
    pub name_en: String,
    pub tier: u8,
    pub enchantment: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedPlayer {
    pub object_id: i64,
    pub guid: String,
    pub name: String,
    pub guild_name: String,
    pub is_party_member: bool,
    pub is_self: bool,
    pub slots: Vec<EquippedSlotView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketOrderEntry {
    pub id: i64,
    pub is_request: bool,
    pub item_unique_name: String,
    pub item_name_fr: String,
    pub amount: i32,
    pub unit_price_silver: f64,
    pub total_price_silver: f64,
    pub quality_level: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MailNotificationEntry {
    pub mail_id: i64,
    pub item_unique_name: String,
    pub item_name_fr: String,
    pub amount: i32,
    pub unit_price_silver: f64,
    pub total_price_silver: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TradeLogEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub player1_silver: f64,
    pub player2_silver: f64,
    pub sales_tax: f64,
    pub item_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPlayerProfile {
    pub object_id: i64,
    pub username: String,
    pub guild_name: String,
    pub alliance_name: String,
    pub current_map_index: String,
    pub current_map_name_fr: String,
    pub silver: f64,
    pub gold: f64,
    pub focus_points: f64,
    pub max_focus_points: f64,
    pub learning_points: f64,
    pub reputation: f64,
    pub is_respec_active: bool,
    pub in_combat: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkDiagnostics {
    /// Datagrams received, readable or not: tells a silent network from a changed protocol.
    pub datagrams_seen: u64,
    pub packets_processed: u64,
    pub commands_processed: u64,
    pub telemetry_events_processed: u64,
    pub crc_mismatches: u64,
    pub pending_fragments: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionZoneSummary {
    pub cluster_index: String,
    pub name_fr: String,
    pub name_en: String,
    pub kind: String,
    pub tier: u8,
    pub entered_at_ms: u64,
    pub duration_seconds: f64,
    pub fame: f64,
    pub silver: f64,
    pub gathering_nodes: u32,
    pub gathering_resources: i64,
    pub kills: u32,
    pub deaths: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedSession {
    pub id: String,
    pub label: String,
    pub started_at_ms: u64,
    pub ended_at_ms: u64,
    pub duration_seconds: f64,
    pub map_name_fr: String,
    pub fame: f64,
    pub fame_per_hour: f64,
    pub silver: f64,
    pub silver_per_hour: f64,
    pub respec_points: f64,
    pub might: f64,
    pub favor: f64,
    pub kills: u32,
    pub deaths: u32,
    #[serde(default)]
    pub zone_fame: f64,
    #[serde(default)]
    pub satchel_fame: f64,
    #[serde(default)]
    pub respec_paid_silver: f64,
    #[serde(default)]
    pub guild_tax_paid: f64,
    #[serde(default)]
    pub cluster_tax_paid: f64,
    #[serde(default)]
    pub repair_costs: f64,
    #[serde(default)]
    pub season_points: i32,
    #[serde(default)]
    pub factions: Vec<FactionCitySummary>,
    #[serde(default)]
    pub zones: Vec<SessionZoneSummary>,
    #[serde(default)]
    pub combat_players: Vec<DamageMeterPlayer>,
    #[serde(default)]
    pub dungeons: Vec<DungeonRun>,
    #[serde(default)]
    pub gathering_totals: GatheringTotals,
    #[serde(default)]
    pub gathering_log: Vec<GatheringEntry>,
    #[serde(default)]
    pub loot_log: Vec<LootLogEntry>,
    #[serde(default)]
    pub trades: Vec<TradeLogEntry>,
}

/// An archive in the polled state; [`AnalyzerEngine::archived_session`] has the rest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchivedSessionSummary {
    pub id: String,
    pub label: String,
    pub ended_at_ms: u64,
    pub duration_seconds: f64,
    pub fame: f64,
    pub silver: f64,
}

impl From<&ArchivedSession> for ArchivedSessionSummary {
    fn from(s: &ArchivedSession) -> Self {
        Self {
            id: s.id.clone(),
            label: s.label.clone(),
            ended_at_ms: s.ended_at_ms,
            duration_seconds: s.duration_seconds,
            fame: s.fame,
            silver: s.silver,
        }
    }
}

/// What the UI asks for every second. Saved fights and archives are only listed: with their
/// details, a full history weighed 8 MB each time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSnapshot {
    pub catalog_version: String,
    pub catalog_item_count: usize,
    pub catalog_spell_count: usize,
    pub catalog_recipe_count: usize,
    #[serde(default)]
    pub catalog_cluster_count: usize,
    #[serde(default)]
    pub catalog_weapon_spell_count: usize,
    pub local_player: LocalPlayerProfile,
    pub combat_seconds: f64,
    pub total_party_damage: i64,
    pub total_party_heal: i64,
    pub total_party_taken: i64,
    pub meter_players: Vec<DamageMeterPlayer>,
    pub snapshots: Vec<MeterSnapshotSummary>,
    pub session: SessionStats,
    pub archived_sessions: Vec<ArchivedSessionSummary>,
    pub dungeons: Vec<DungeonRun>,
    pub gathering_totals: GatheringTotals,
    pub gathering_log: Vec<GatheringEntry>,
    pub loot_log: Vec<LootLogEntry>,
    pub inspected_players: Vec<InspectedPlayer>,
    pub market_orders: Vec<MarketOrderEntry>,
    pub mail_notifications: Vec<MailNotificationEntry>,
    pub trades: Vec<TradeLogEntry>,
    #[serde(default)]
    pub live_session_zones: Vec<SessionZoneSummary>,
    #[serde(default)]
    pub live_session_combat_players: Vec<DamageMeterPlayer>,
    #[serde(default)]
    pub live_session_dungeons: Vec<DungeonRun>,
    #[serde(default)]
    pub live_session_gathering_totals: GatheringTotals,
    #[serde(default)]
    pub live_session_gathering_log: Vec<GatheringEntry>,
    #[serde(default)]
    pub live_session_loot_log: Vec<LootLogEntry>,
    #[serde(default)]
    pub live_session_trades: Vec<TradeLogEntry>,
    pub network: NetworkDiagnostics,
}

/// Subset of session history persisted to disk across application restarts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedHistory {
    // Required: written by every version, so an unrelated JSON file is refused, not read as empty.
    pub snapshots: Vec<MeterSnapshot>,
    #[serde(default)]
    pub archived_sessions: Vec<ArchivedSession>,
    #[serde(default)]
    pub dungeons: Vec<DungeonRun>,
    #[serde(default)]
    pub gathering_totals: GatheringTotals,
    #[serde(default)]
    pub gathering_log: Vec<GatheringEntry>,
    #[serde(default)]
    pub loot_log: Vec<LootLogEntry>,
}
