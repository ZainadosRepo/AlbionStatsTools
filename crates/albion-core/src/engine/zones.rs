//! Zones crossed and instanced runs (dungeons, Mists, Hellgates).

use super::*;

impl AnalyzerEngine {
    pub(super) fn is_instanced_cluster_kind(kind: &str, index: &str) -> bool {
        let upper_index = index.to_ascii_uppercase();
        matches!(
            kind,
            "mists"
                | "soloDungeon"
                | "groupDungeon"
                | "avalonianDungeon"
                | "hellgate"
                | "corruptedDungeon"
                | "abyssalDepths"
        ) || upper_index.starts_with("MISTS")
            || upper_index.starts_with("RD_")
            || upper_index.starts_with("HELLGATE")
            || upper_index.starts_with("CORRUPTED")
            || upper_index.starts_with("ABYSSAL")
            || upper_index.contains("@MISTS")
            || upper_index.contains("@RANDOMDUNGEON")
            || upper_index.contains("@CORRUPTEDDUNGEON")
            || upper_index.contains("@HELLCLUSTER")
            || upper_index.contains("@HELLDUNGEON")
            || upper_index.contains("@MISTSDUNGEON")
    }

    pub(super) fn extract_tier_hint(s: &str) -> Option<u8> {
        let bytes = s.as_bytes();
        for i in 0..bytes.len().saturating_sub(1) {
            if (bytes[i] == b'T' || bytes[i] == b't') && (b'4'..=b'8').contains(&bytes[i + 1]) {
                let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
                let next_ok = i + 2 >= bytes.len() || !bytes[i + 2].is_ascii_alphanumeric();
                if prev_ok && next_ok {
                    return Some(bytes[i + 1] - b'0');
                }
            }
        }
        None
    }

    pub(super) fn resolve_cluster_metadata(
        &self,
        index: &str,
        world_map_data_type: &str,
        island_name: &str,
        mists_dungeon_tier: i32,
    ) -> (String, String, String, u8, bool) {
        if let Some(c) = self.catalog.cluster(index) {
            if !c.name_fr.is_empty() {
                let is_instanced = Self::is_instanced_cluster_kind(&c.kind, index);
                return (
                    c.name_fr.clone(),
                    c.name_en.clone(),
                    c.kind.clone(),
                    c.tier,
                    is_instanced,
                );
            }
        }

        let upper_index = index.to_ascii_uppercase();
        let upper_type = world_map_data_type.to_ascii_uppercase();
        let has_token = |tok: &str| upper_index.contains(tok) || upper_type.contains(tok);

        let (kind, fallback_fr, fallback_en, instanced_hint) =
            if has_token("@HELLDUNGEON") || has_token("ABYSSAL") {
                (
                    "abyssalDepths".to_string(),
                    "Profondeurs Abyssales".to_string(),
                    "Abyssal Depths".to_string(),
                    true,
                )
            } else if has_token("@HELLCLUSTER") || has_token("HELLGATE") {
                (
                    "hellgate".to_string(),
                    "Hellgate".to_string(),
                    "Hellgate".to_string(),
                    true,
                )
            } else if has_token("@CORRUPTEDDUNGEON") || has_token("CORRUPTED") {
                (
                    "corruptedDungeon".to_string(),
                    "Donjon Corrompu".to_string(),
                    "Corrupted Dungeon".to_string(),
                    true,
                )
            } else if has_token("@MISTSDUNGEON") || has_token("MISTSDUNGEON") {
                (
                    "mists".to_string(),
                    "Donjon des Brumes".to_string(),
                    "Mists Dungeon".to_string(),
                    true,
                )
            } else if has_token("@MISTS")
                || upper_index.starts_with("MISTS")
                || upper_type == "MISTS"
                || upper_type.contains("MISTS_")
                || upper_type.contains("_MISTS")
            {
                let (fr, en) = if has_token("DUO") {
                    ("Brumes (Duo)", "Mists (Duo)")
                } else {
                    ("Brumes", "Mists")
                };
                ("mists".to_string(), fr.to_string(), en.to_string(), true)
            } else if has_token("@RANDOMDUNGEON")
                || upper_index.starts_with("RD_")
                || has_token("RANDOMDUNGEON")
                || upper_type.contains("_RD_")
            {
                if has_token("AVALON") {
                    (
                        "avalonianDungeon".to_string(),
                        "Donjon Avalonien".to_string(),
                        "Avalonian Dungeon".to_string(),
                        true,
                    )
                } else if has_token("GROUP") || has_token("VET") {
                    (
                        "groupDungeon".to_string(),
                        "Donjon de Groupe".to_string(),
                        "Group Dungeon".to_string(),
                        true,
                    )
                } else {
                    (
                        "soloDungeon".to_string(),
                        "Donjon aléatoire".to_string(),
                        "Random Dungeon".to_string(),
                        true,
                    )
                }
            } else if has_token("@ISLAND") || !island_name.trim().is_empty() {
                let label = if !island_name.trim().is_empty() {
                    island_name.trim().to_string()
                } else {
                    "Île personnelle".to_string()
                };
                ("island".to_string(), label.clone(), label, false)
            } else if has_token("@HIDEOUT") {
                (
                    "hideout".to_string(),
                    "Repaire".to_string(),
                    "Hideout".to_string(),
                    false,
                )
            } else if has_token("@EXPEDITION") {
                (
                    "expedition".to_string(),
                    "Expédition".to_string(),
                    "Expedition".to_string(),
                    false,
                )
            } else if has_token("@ARENA") {
                (
                    "arena".to_string(),
                    "Arène".to_string(),
                    "Arena".to_string(),
                    false,
                )
            } else if has_token("@DRAGONAREA") {
                (
                    "openWorld".to_string(),
                    "Zone Dragon".to_string(),
                    "Dragon Area".to_string(),
                    false,
                )
            } else {
                let fallback_kind = if !world_map_data_type.trim().is_empty() {
                    world_map_data_type.trim().to_string()
                } else {
                    "openWorld".to_string()
                };
                let label = if !island_name.trim().is_empty() {
                    island_name.trim().to_string()
                } else if !index.trim().is_empty() {
                    format!("Zone {index}")
                } else {
                    "Zone inconnue".to_string()
                };
                let instanced = Self::is_instanced_cluster_kind(&fallback_kind, index);
                (fallback_kind, label.clone(), label, instanced)
            };

        let tier = if (4..=8).contains(&mists_dungeon_tier) {
            mists_dungeon_tier as u8
        } else {
            Self::extract_tier_hint(world_map_data_type)
                .or_else(|| Self::extract_tier_hint(index))
                .unwrap_or(if instanced_hint { 6 } else { 4 })
        };

        let is_instanced = instanced_hint || Self::is_instanced_cluster_kind(&kind, index);
        (fallback_fr, fallback_en, kind, tier, is_instanced)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn record_live_zone(
        &mut self,
        index: &str,
        name_fr: &str,
        name_en: &str,
        kind: &str,
        tier: u8,
        now_ms: u64,
        from_join: bool,
    ) {
        let trimmed = index.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(cur) = self.live_session_zones.first_mut() {
            if cur.cluster_index == trimmed {
                if !from_join {
                    if cur.name_fr.starts_with("Zone ") || !name_fr.starts_with("Zone ") {
                        cur.name_fr = name_fr.to_string();
                        cur.name_en = name_en.to_string();
                    }
                    cur.kind = kind.to_string();
                    cur.tier = tier;
                }
                return;
            }
            cur.duration_seconds =
                ((now_ms.saturating_sub(cur.entered_at_ms)) as f64 / 1000.0).max(1.0);
        }
        self.live_session_zones.insert(
            0,
            SessionZoneSummary {
                cluster_index: trimmed.to_string(),
                name_fr: name_fr.to_string(),
                name_en: name_en.to_string(),
                kind: kind.to_string(),
                tier,
                entered_at_ms: now_ms,
                duration_seconds: 0.0,
                fame: 0.0,
                silver: 0.0,
                gathering_nodes: 0,
                gathering_resources: 0,
                kills: 0,
                deaths: 0,
            },
        );
        if self.live_session_zones.len() > MAX_SESSION_ZONES {
            self.live_session_zones.truncate(MAX_SESSION_ZONES);
        }
    }

    pub(super) fn ensure_live_zone(&mut self, _now_ms: u64) -> Option<&mut SessionZoneSummary> {
        if self.live_session_zones.is_empty() {
            let idx = if !self.local_player.current_map_index.trim().is_empty() {
                self.local_player.current_map_index.clone()
            } else {
                "UNKNOWN".to_string()
            };
            let (resolved_fr, resolved_en, resolved_kind, resolved_tier, _) = if idx != "UNKNOWN" {
                self.resolve_cluster_metadata(&idx, "", "", 0)
            } else {
                let label = if self
                    .local_player
                    .current_map_name_fr
                    .starts_with("En attente")
                {
                    "Zone en cours".to_string()
                } else {
                    self.local_player.current_map_name_fr.clone()
                };
                (label.clone(), label, "openWorld".to_string(), 4, false)
            };
            self.live_session_zones.push(SessionZoneSummary {
                cluster_index: idx,
                name_fr: resolved_fr,
                name_en: resolved_en,
                kind: resolved_kind,
                tier: resolved_tier,
                entered_at_ms: self.session_start_ms,
                duration_seconds: 0.0,
                fame: 0.0,
                silver: 0.0,
                gathering_nodes: 0,
                gathering_resources: 0,
                kills: 0,
                deaths: 0,
            });
        }
        self.live_session_zones.first_mut()
    }

    pub(super) fn handle_cluster_change(
        &mut self,
        index: &str,
        world_map_data_type: &str,
        island_name: &str,
        mists_dungeon_tier: i32,
        now_ms: u64,
    ) {
        if self.local_player.in_combat || self.combat_start_ms.is_some() {
            self.maybe_auto_snapshot_combat(now_ms);
            self.local_player.in_combat = false;
        }

        // Purge transient non-party entities and ground items from the previous zone
        self.discovered_items.clear();
        self.opened_chests.clear();
        self.opened_caged_wisps.clear();
        self.last_player_health.clear();
        self.pending_equipment.clear();
        self.entities.retain(|_, e| e.is_party || e.is_self);
        self.guid_to_object_id
            .retain(|_, obj_id| self.entities.contains_key(obj_id));
        self.awaiting_cluster_respawn = true;

        // Finalize any currently active dungeon run (global + live session)
        if let Some(prev) = self.dungeons.first_mut().filter(|d| d.is_active) {
            prev.is_active = false;
            let elapsed_s = ((now_ms.saturating_sub(prev.started_at_ms)) as f64 / 1000.0).max(1.0);
            prev.duration_seconds = elapsed_s;
            prev.fame_per_hour = prev.fame / (elapsed_s / 3600.0);
            self.dirty_history = true;
        }
        if let Some(prev) = self
            .live_session_dungeons
            .first_mut()
            .filter(|d| d.is_active)
        {
            prev.is_active = false;
            let elapsed_s = ((now_ms.saturating_sub(prev.started_at_ms)) as f64 / 1000.0).max(1.0);
            prev.duration_seconds = elapsed_s;
            prev.fame_per_hour = prev.fame / (elapsed_s / 3600.0);
        }

        let (name_fr, name_en, kind, tier, is_instanced) = self.resolve_cluster_metadata(
            index,
            world_map_data_type,
            island_name,
            mists_dungeon_tier,
        );

        self.local_player.current_map_index = index.to_string();
        self.local_player.current_map_name_fr = name_fr.clone();
        self.record_live_zone(index, &name_fr, &name_en, &kind, tier, now_ms, false);

        if is_instanced {
            let id = self.alloc_id();
            let run = DungeonRun {
                id,
                cluster_index: index.to_string(),
                name_fr,
                name_en,
                kind,
                tier,
                is_active: true,
                started_at_ms: now_ms,
                duration_seconds: 0.0,
                fame: 0.0,
                fame_per_hour: 0.0,
                silver: 0.0,
                respec: 0.0,
                might: 0.0,
                favor: 0.0,
                chests_opened: 0,
                caged_wisps_opened: 0,
            };
            self.dungeons.insert(0, run.clone());
            if self.dungeons.len() > MAX_DUNGEON_RUNS {
                self.dungeons.truncate(MAX_DUNGEON_RUNS);
            }
            self.live_session_dungeons.insert(0, run);
            if self.live_session_dungeons.len() > MAX_DUNGEON_RUNS {
                self.live_session_dungeons.truncate(MAX_DUNGEON_RUNS);
            }
            self.dirty_history = true;
        }
    }

    /// Clears all recorded dungeon, mist, and corrupted runs.
    pub fn clear_dungeons(&mut self) {
        self.dungeons.clear();
        self.live_session_dungeons.clear();
        self.opened_chests.clear();
        self.opened_caged_wisps.clear();
        self.dirty_history = true;
    }

    pub(super) fn finalize_live_zones_snapshot(&self, current_ms: u64) -> Vec<SessionZoneSummary> {
        let mut zones = self.live_session_zones.clone();
        if let Some(active) = zones.first_mut() {
            if active.duration_seconds <= 0.0 {
                active.duration_seconds =
                    ((current_ms.saturating_sub(active.entered_at_ms)) as f64 / 1000.0).max(1.0);
            }
        }
        zones
    }
}
