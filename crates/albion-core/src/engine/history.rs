//! Session totals, archives, and what is saved between two launches.

use super::*;
use std::hash::Hash;

fn renumber_duplicates<T, Id: Clone + Eq + Hash>(
    entries: &mut [T],
    id_of: impl Fn(&mut T) -> &mut Id,
    mut next_id: impl FnMut() -> Id,
) {
    let mut seen = HashSet::new();
    for entry in entries {
        let id = id_of(entry);
        if !seen.insert(id.clone()) {
            *id = next_id();
        }
    }
}

impl AnalyzerEngine {
    /// Resets live session counters (Fame, Silver, ReSpec, Might, Favor, Factions, Kills/Deaths)
    /// and live-session detail accumulators.
    pub fn reset_session_counters(&mut self, now_ms: u64) {
        self.session_start_ms = now_ms;
        self.last_now_ms = now_ms;
        self.session = SessionStats {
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
        };
        for val in self.faction_map.values_mut() {
            *val = (0.0, 0.0, 0.0);
        }
        self.live_session_zones.clear();
        self.live_session_combat.clear();
        self.live_session_dungeons.clear();
        self.live_session_gathering_totals = GatheringTotals::default();
        self.live_session_gathering_log.clear();
        self.live_session_loot_log.clear();
        self.live_session_trades.clear();
    }

    /// Resets session counters and purges live instances, gathering log, and loot history.
    pub fn reset_session(&mut self, now_ms: u64) {
        self.reset_session_counters(now_ms);
        self.dungeons.clear();
        self.opened_chests.clear();
        self.opened_caged_wisps.clear();
        self.gathering_totals = GatheringTotals::default();
        self.gathering_log.clear();
        self.loot_log.clear();
        self.market_orders.clear();
        self.mail_notifications.clear();
        self.trades.clear();
        self.dirty_history = true;
    }

    pub fn has_session_activity(&self) -> bool {
        self.session.fame > 0.0
            || self.session.silver > 0.0
            || self.session.respec_points > 0.0
            || self.session.might > 0.0
            || self.session.favor > 0.0
            || self.session.kills > 0
            || self.session.deaths > 0
            || self.live_session_gathering_totals.total_nodes > 0
            || !self.live_session_combat.is_empty()
            || !self.live_session_dungeons.is_empty()
            || !self.live_session_loot_log.is_empty()
            || !self.live_session_trades.is_empty()
            || self
                .faction_map
                .values()
                .any(|&(c, r, f)| c > 0.0 || r > 0.0 || f > 0.0)
    }

    /// Archives the current live session (metrics, factions, zones, combats, dungeons, gathering, loot, trades)
    /// into `archived_sessions` (persisted to disk) and resets live session accumulators for the next session.
    pub fn archive_session(
        &mut self,
        custom_label: Option<String>,
        now_ms: u64,
    ) -> Option<ArchivedSession> {
        if !self.has_session_activity() {
            return None;
        }
        let ended_at_ms = self.last_now_ms.max(now_ms);
        let duration_seconds =
            ((ended_at_ms.saturating_sub(self.session_start_ms)) as f64 / 1000.0).max(1.0);
        let hours = duration_seconds / 3600.0;
        let id = format!("sess-{}", self.alloc_id());
        let label = custom_label
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.local_player.current_map_name_fr.clone());

        let factions = self.build_faction_summaries();
        let zones = self.finalize_live_zones_snapshot(ended_at_ms);
        let mut dungeons = self.live_session_dungeons.clone();
        if let Some(active) = dungeons.first_mut().filter(|d| d.is_active) {
            active.is_active = false;
            let elapsed_s =
                ((ended_at_ms.saturating_sub(active.started_at_ms)) as f64 / 1000.0).max(1.0);
            active.duration_seconds = elapsed_s;
            active.fame_per_hour = active.fame / (elapsed_s / 3600.0);
        }
        let (_, _, _, _, combat_players) = self.compute_live_session_combat_players();

        let archived = ArchivedSession {
            id,
            label,
            started_at_ms: self.session_start_ms,
            ended_at_ms,
            duration_seconds,
            map_name_fr: self.local_player.current_map_name_fr.clone(),
            fame: self.session.fame,
            fame_per_hour: self.session.fame / hours,
            silver: self.session.silver,
            silver_per_hour: self.session.silver / hours,
            respec_points: self.session.respec_points,
            might: self.session.might,
            favor: self.session.favor,
            kills: self.session.kills,
            deaths: self.session.deaths,
            zone_fame: self.session.zone_fame,
            satchel_fame: self.session.satchel_fame,
            respec_paid_silver: self.session.respec_paid_silver,
            guild_tax_paid: self.session.guild_tax_paid,
            cluster_tax_paid: self.session.cluster_tax_paid,
            repair_costs: self.session.repair_costs,
            season_points: self.session.season_points,
            factions,
            zones,
            combat_players,
            dungeons,
            gathering_totals: self.live_session_gathering_totals.clone(),
            gathering_log: self.live_session_gathering_log.clone(),
            loot_log: self.live_session_loot_log.clone(),
            trades: self.live_session_trades.clone(),
        };
        self.archived_sessions.insert(0, archived.clone());
        if self.archived_sessions.len() > MAX_ARCHIVED_SESSIONS {
            self.archived_sessions.truncate(MAX_ARCHIVED_SESSIONS);
        }
        self.reset_session_counters(ended_at_ms);
        self.dirty_history = true;
        Some(archived)
    }

    pub fn archived_session(&self, id: &str) -> Option<&ArchivedSession> {
        self.archived_sessions.iter().find(|s| s.id == id)
    }

    pub fn delete_archived_session(&mut self, id: &str) -> bool {
        let before = self.archived_sessions.len();
        self.archived_sessions.retain(|s| s.id != id);
        let deleted = self.archived_sessions.len() != before;
        if deleted {
            self.dirty_history = true;
        }
        deleted
    }

    /// Exports persisted history (snapshots, archived sessions, dungeons, gathering, loot) for disk storage.
    pub fn export_history(&self) -> PersistedHistory {
        PersistedHistory {
            snapshots: self.snapshots.clone(),
            archived_sessions: self.archived_sessions.clone(),
            dungeons: self.dungeons.clone(),
            gathering_totals: self.gathering_totals.clone(),
            gathering_log: self.gathering_log.clone(),
            loot_log: self.loot_log.clone(),
        }
    }

    /// Restores persisted history loaded from disk at startup.
    pub fn restore_history(&mut self, mut history: PersistedHistory) {
        history.snapshots.truncate(MAX_SNAPSHOTS);
        history.archived_sessions.truncate(MAX_ARCHIVED_SESSIONS);
        history.dungeons.truncate(MAX_DUNGEON_RUNS);
        history.gathering_log.truncate(MAX_GATHERING_LOG);
        history.loot_log.truncate(MAX_LOOT_LOG);
        for d in &mut history.dungeons {
            d.is_active = false;
        }
        for s in &mut history.archived_sessions {
            for d in &mut s.dungeons {
                d.is_active = false;
            }
        }
        self.reserve_restored_ids(&mut history);
        self.snapshots = history.snapshots;
        self.archived_sessions = history.archived_sessions;
        self.dungeons = history.dungeons;
        self.gathering_totals = history.gathering_totals;
        self.gathering_log = history.gathering_log;
        self.loot_log = history.loot_log;
    }

    /// Continues numbering after the restored entries. Versions up to 0.7.2 restarted at 1 on every
    /// launch: entries sharing an id are renumbered, or deleting one would delete them all.
    pub(super) fn reserve_restored_ids(&mut self, history: &mut PersistedHistory) {
        let numbered = |id: &str| id.rsplit('-').next().and_then(|n| n.parse().ok());
        let highest = (history.snapshots.iter().filter_map(|s| numbered(&s.id)))
            .chain((history.archived_sessions.iter()).filter_map(|s| numbered(&s.id)))
            .chain(history.dungeons.iter().map(|d| d.id))
            .chain(history.gathering_log.iter().map(|g| g.id))
            .chain(history.loot_log.iter().map(|l| l.id))
            .max()
            .unwrap_or(0);
        self.next_seq_id = self.next_seq_id.max(highest.saturating_add(1));

        renumber_duplicates(
            &mut history.snapshots,
            |s| &mut s.id,
            || format!("snap-{}", self.alloc_id()),
        );
        renumber_duplicates(
            &mut history.archived_sessions,
            |s| &mut s.id,
            || format!("sess-{}", self.alloc_id()),
        );
        renumber_duplicates(&mut history.dungeons, |d| &mut d.id, || self.alloc_id());
        renumber_duplicates(
            &mut history.gathering_log,
            |g| &mut g.id,
            || self.alloc_id(),
        );
        renumber_duplicates(&mut history.loot_log, |l| &mut l.id, || self.alloc_id());
    }

    pub(super) fn build_faction_summaries(&self) -> Vec<FactionCitySummary> {
        self.faction_map
            .iter()
            .map(|(city, &(coins, rank_pts, flag_pts))| FactionCitySummary {
                city: city.label_fr().to_string(),
                coins,
                rank_points: rank_pts,
                flag_points: flag_pts,
            })
            .collect()
    }
}
