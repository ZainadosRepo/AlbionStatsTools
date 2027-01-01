//! Damage, heal and taken meter, and its saved snapshots.

use super::*;

impl AnalyzerEngine {
    pub(super) fn process_health_tick(&mut self, tick: &HealthTick, now_ms: u64) {
        if tick.health_change.abs() < 0.01 {
            return;
        }
        let amount = tick.health_change.abs().round() as i64;
        if amount <= 0 {
            return;
        }

        let is_damage = tick.health_change <= 0.0;
        let spell_idx = if tick.causing_spell_index <= 0 {
            0
        } else {
            tick.causing_spell_index
        };

        // Check if target is already at max health for overheal classification
        let prev_health = self
            .last_player_health
            .get(&tick.affected_object_id)
            .copied();
        let is_max_health_reached = !is_damage
            && prev_health
                .map(|last| (last - tick.new_health_value).abs() < 1e-6)
                .unwrap_or(false);
        self.last_player_health
            .insert(tick.affected_object_id, tick.new_health_value);

        let causer_in_party = self
            .entities
            .get(&tick.causer_id)
            .map(|e| e.is_party || e.is_self)
            .unwrap_or(false);
        let affected_in_party = self
            .entities
            .get(&tick.affected_object_id)
            .map(|e| e.is_party || e.is_self)
            .unwrap_or(false);

        if !causer_in_party && !affected_in_party {
            return;
        }

        self.combat_start_ms = Some(self.combat_start_ms.map_or(now_ms, |s| s.min(now_ms)));
        self.combat_end_ms = Some(self.combat_end_ms.map_or(now_ms, |e| e.max(now_ms)));

        if causer_in_party && tick.causer_id != 0 {
            let weapon_inferred = self
                .catalog
                .infer_weapon_from_spell_with_specificity(spell_idx)
                .map(|(w, spec)| (w.index, spec));
            let causer_snapshot = {
                let causer = self.ensure_entity(tick.causer_id);
                if causer.weapon_specificity < 4 {
                    if let Some((w_id, spec)) = weapon_inferred {
                        if spec > causer.weapon_specificity {
                            causer.equipment.main_hand = w_id;
                            causer.weapon_specificity = spec;
                        }
                    }
                }
                causer.first_combat_ms =
                    Some(causer.first_combat_ms.map_or(now_ms, |s| s.min(now_ms)));
                causer.last_combat_ms =
                    Some(causer.last_combat_ms.map_or(now_ms, |e| e.max(now_ms)));

                let spell = causer.spells.entry(spell_idx).or_default();
                spell.ticks += 1;
                if is_damage {
                    causer.damage += amount;
                    spell.damage += amount;
                } else if is_max_health_reached {
                    causer.overhealed += amount;
                    spell.overhealed += amount;
                } else {
                    causer.heal += amount;
                    spell.heal += amount;
                }
                (
                    causer.guid,
                    causer.name.clone(),
                    causer.guild_name.clone(),
                    causer.is_party,
                    causer.is_self,
                    causer.equipment.clone(),
                    causer.weapon_specificity,
                )
            };

            let (c_guid, c_name, c_guild, c_party, c_self, c_equip, c_spec) = causer_snapshot;
            let sc_key = Self::session_combat_key(tick.causer_id, c_guid);
            let sc_ent = self
                .live_session_combat
                .entry(sc_key)
                .or_insert_with(|| InternalEntity {
                    object_id: tick.causer_id,
                    guid: c_guid,
                    name: c_name.clone(),
                    guild_name: c_guild.clone(),
                    is_party: c_party,
                    is_self: c_self,
                    equipment: c_equip.clone(),
                    weapon_specificity: c_spec,
                    damage: 0,
                    heal: 0,
                    overhealed: 0,
                    taken_damage: 0,
                    first_combat_ms: None,
                    last_combat_ms: None,
                    spells: BTreeMap::new(),
                });
            sc_ent.object_id = tick.causer_id;
            if !Self::is_placeholder_player_name(&c_name) {
                sc_ent.name = c_name;
            }
            if !c_guild.is_empty() {
                sc_ent.guild_name = c_guild;
            }
            sc_ent.is_party |= c_party;
            sc_ent.is_self |= c_self;
            if c_equip.main_hand > 0
                && (sc_ent.equipment.main_hand == 0 || c_spec >= sc_ent.weapon_specificity)
            {
                sc_ent.equipment.main_hand = c_equip.main_hand;
                sc_ent.weapon_specificity = c_spec;
            }
            sc_ent.first_combat_ms = Some(sc_ent.first_combat_ms.map_or(now_ms, |s| s.min(now_ms)));
            sc_ent.last_combat_ms = Some(sc_ent.last_combat_ms.map_or(now_ms, |e| e.max(now_ms)));
            let sc_spell = sc_ent.spells.entry(spell_idx).or_default();
            sc_spell.ticks += 1;
            if is_damage {
                sc_ent.damage += amount;
                sc_spell.damage += amount;
            } else if is_max_health_reached {
                sc_ent.overhealed += amount;
                sc_spell.overhealed += amount;
            } else {
                sc_ent.heal += amount;
                sc_spell.heal += amount;
            }
        }

        if is_damage && affected_in_party && tick.affected_object_id != 0 {
            let affected_snapshot = {
                let affected = self.ensure_entity(tick.affected_object_id);
                affected.taken_damage += amount;
                affected.first_combat_ms =
                    Some(affected.first_combat_ms.map_or(now_ms, |s| s.min(now_ms)));
                affected.last_combat_ms =
                    Some(affected.last_combat_ms.map_or(now_ms, |e| e.max(now_ms)));
                (
                    affected.guid,
                    affected.name.clone(),
                    affected.guild_name.clone(),
                    affected.is_party,
                    affected.is_self,
                    affected.equipment.clone(),
                    affected.weapon_specificity,
                )
            };

            let (a_guid, a_name, a_guild, a_party, a_self, a_equip, a_spec) = affected_snapshot;
            let sc_key = Self::session_combat_key(tick.affected_object_id, a_guid);
            let sc_ent = self
                .live_session_combat
                .entry(sc_key)
                .or_insert_with(|| InternalEntity {
                    object_id: tick.affected_object_id,
                    guid: a_guid,
                    name: a_name.clone(),
                    guild_name: a_guild.clone(),
                    is_party: a_party,
                    is_self: a_self,
                    equipment: a_equip,
                    weapon_specificity: a_spec,
                    damage: 0,
                    heal: 0,
                    overhealed: 0,
                    taken_damage: 0,
                    first_combat_ms: None,
                    last_combat_ms: None,
                    spells: BTreeMap::new(),
                });
            sc_ent.object_id = tick.affected_object_id;
            if !Self::is_placeholder_player_name(&a_name) {
                sc_ent.name = a_name;
            }
            if !a_guild.is_empty() {
                sc_ent.guild_name = a_guild;
            }
            sc_ent.is_party |= a_party;
            sc_ent.is_self |= a_self;
            sc_ent.taken_damage += amount;
            sc_ent.first_combat_ms = Some(sc_ent.first_combat_ms.map_or(now_ms, |s| s.min(now_ms)));
            sc_ent.last_combat_ms = Some(sc_ent.last_combat_ms.map_or(now_ms, |e| e.max(now_ms)));
        }
    }

    /// Resets the current combat Damage/Heal/Taken meter while keeping saved snapshots.
    pub fn reset_meter(&mut self) {
        self.combat_start_ms = None;
        self.combat_end_ms = None;
        self.last_auto_snapshot_combat_ms = None;
        self.last_player_health.clear();
        for ent in self.entities.values_mut() {
            ent.damage = 0;
            ent.heal = 0;
            ent.overhealed = 0;
            ent.taken_damage = 0;
            ent.first_combat_ms = None;
            ent.last_combat_ms = None;
            ent.spells.clear();
        }
    }

    /// Automatically archives a snapshot when exiting a meaningful fight (>= 500 output)
    /// if the current combat has not already been snapshotted.
    pub(super) fn maybe_auto_snapshot_combat(&mut self, now_ms: u64) {
        let Some(start_ms) = self.combat_start_ms else {
            return;
        };
        if self.last_auto_snapshot_combat_ms == Some(start_ms) {
            return;
        }
        let (combat_seconds, total_damage, total_heal, total_taken, players) =
            self.compute_meter_players();
        if players.is_empty() || (total_damage + total_heal + total_taken) < 500 {
            return;
        }
        let auto_label = format!(
            "Auto • {} ({:.0}s)",
            self.local_player.current_map_name_fr, combat_seconds
        );
        let _ = self.take_snapshot(Some(auto_label), now_ms);
    }

    /// Saves the current combat meter state as a named snapshot.
    pub fn take_snapshot(
        &mut self,
        custom_label: Option<String>,
        now_ms: u64,
    ) -> Option<MeterSnapshot> {
        let (combat_seconds, total_damage, total_heal, total_taken, players) =
            self.compute_meter_players();
        if players.is_empty() {
            return None;
        }
        self.last_auto_snapshot_combat_ms = self.combat_start_ms;
        let id = format!("snap-{}", self.alloc_id());
        let label = custom_label
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                format!(
                    "{} ({:.0}s)",
                    self.local_player.current_map_name_fr, combat_seconds
                )
            });
        let snap = MeterSnapshot {
            id,
            label,
            timestamp_ms: now_ms,
            map_name_fr: self.local_player.current_map_name_fr.clone(),
            combat_seconds,
            total_damage,
            total_heal,
            total_taken,
            players,
        };
        self.snapshots.insert(0, snap.clone());
        if self.snapshots.len() > MAX_SNAPSHOTS {
            self.snapshots.truncate(MAX_SNAPSHOTS);
        }
        self.dirty_history = true;
        Some(snap)
    }

    pub fn meter_snapshot(&self, id: &str) -> Option<&MeterSnapshot> {
        self.snapshots.iter().find(|s| s.id == id)
    }

    pub fn delete_snapshot(&mut self, id: &str) -> bool {
        let before = self.snapshots.len();
        self.snapshots.retain(|s| s.id != id);
        let deleted = self.snapshots.len() != before;
        if deleted {
            self.dirty_history = true;
        }
        deleted
    }

    pub(super) fn compute_live_session_combat_players(
        &self,
    ) -> (f64, i64, i64, i64, Vec<DamageMeterPlayer>) {
        let min_s = self
            .live_session_combat
            .values()
            .filter_map(|e| e.first_combat_ms)
            .min();
        let max_e = self
            .live_session_combat
            .values()
            .filter_map(|e| e.last_combat_ms)
            .max();
        let fallback_secs = match (min_s, max_e) {
            (Some(s), Some(e)) => ((e.saturating_sub(s) as f64) / 1000.0).max(1.0),
            _ => 0.0,
        };
        self.compute_meter_players_from(self.live_session_combat.values(), fallback_secs)
    }

    pub(super) fn compute_meter_players(&self) -> (f64, i64, i64, i64, Vec<DamageMeterPlayer>) {
        let global_combat_secs = match (self.combat_start_ms, self.combat_end_ms) {
            (Some(s), Some(e)) => ((e.saturating_sub(s) as f64) / 1000.0).max(1.0),
            _ => 0.0,
        };
        self.compute_meter_players_from(self.entities.values(), global_combat_secs)
    }

    pub(super) fn compute_meter_players_from<'a, I>(
        &self,
        entities_iter: I,
        global_combat_secs: f64,
    ) -> (f64, i64, i64, i64, Vec<DamageMeterPlayer>)
    where
        I: Iterator<Item = &'a InternalEntity> + Clone,
    {
        let mut total_damage = 0i64;
        let mut total_heal = 0i64;
        let mut total_taken = 0i64;

        for ent in entities_iter.clone() {
            if !ent.is_party && !ent.is_self {
                continue;
            }
            total_damage += ent.damage;
            total_heal += ent.heal;
            total_taken += ent.taken_damage;
        }

        let mut players = Vec::new();
        for ent in entities_iter {
            if (!ent.is_party && !ent.is_self)
                || (ent.damage == 0
                    && ent.heal == 0
                    && ent.overhealed == 0
                    && ent.taken_damage == 0)
            {
                continue;
            }

            let player_secs = match (ent.first_combat_ms, ent.last_combat_ms) {
                (Some(s), Some(e)) if e > s => ((e - s) as f64 / 1000.0).max(1.0),
                _ => global_combat_secs.max(1.0),
            };

            let weapon_item = self.catalog.item(ent.equipment.main_hand);
            let weapon_unique_name = weapon_item
                .map(|i| i.unique_name.clone())
                .unwrap_or_else(|| "UNARMED".into());
            let weapon_name_fr = weapon_item
                .map(|i| i.name_fr.clone())
                .unwrap_or_else(|| "Arme non inspectée".into());
            let weapon_name_en = weapon_item
                .map(|i| i.name_en.clone())
                .unwrap_or_else(|| "Uninspected Weapon".into());

            let dps = (ent.damage as f64) / player_secs;
            let hps = (ent.heal as f64) / player_secs;
            let total_raw_healing = ent.heal + ent.overhealed;
            let overheal_percent = if total_raw_healing > 0 {
                (100.0 / (total_raw_healing as f64)) * (ent.overhealed as f64)
            } else {
                0.0
            };
            let damage_percentage = if total_damage > 0 {
                (100.0 / (total_damage as f64)) * (ent.damage as f64)
            } else {
                0.0
            };
            let heal_percentage = if total_heal > 0 {
                (100.0 / (total_heal as f64)) * (ent.heal as f64)
            } else {
                0.0
            };
            let taken_damage_percentage = if total_taken > 0 {
                (100.0 / (total_taken as f64)) * (ent.taken_damage as f64)
            } else {
                0.0
            };

            let player_total_output = (ent.damage + ent.heal).max(1) as f64;
            let mut spells: Vec<SpellStat> = ent
                .spells
                .iter()
                .map(|(&sp_idx, acc)| {
                    let meta = self.catalog.spell(sp_idx);
                    let unique_name = meta
                        .map(|s| s.unique_name.clone())
                        .unwrap_or_else(|| format!("SPELL_{sp_idx}"));
                    let name_fr = meta
                        .map(|s| s.name_fr.clone())
                        .unwrap_or_else(|| format!("Sort #{sp_idx}"));
                    let name_en = meta
                        .map(|s| s.name_en.clone())
                        .unwrap_or_else(|| format!("Spell #{sp_idx}"));
                    let category = meta
                        .map(|s| s.category.clone())
                        .unwrap_or_else(|| "damage".into());
                    let ui_sprite = meta.and_then(|s| s.ui_sprite.clone());
                    let combined = (acc.damage + acc.heal) as f64;
                    SpellStat {
                        spell_index: sp_idx,
                        unique_name,
                        name_fr,
                        name_en,
                        category,
                        ui_sprite,
                        ticks: acc.ticks,
                        damage: acc.damage,
                        heal: acc.heal,
                        overhealed: acc.overhealed,
                        share_percent: (combined / player_total_output) * 100.0,
                        dps: (acc.damage as f64) / player_secs,
                        hps: (acc.heal as f64) / player_secs,
                    }
                })
                .collect();
            spells.sort_by_key(|a| std::cmp::Reverse(a.damage + a.heal));

            players.push(DamageMeterPlayer {
                object_id: ent.object_id,
                guid: ent.guid.to_uuid_string(),
                name: ent.name.clone(),
                guild_name: ent.guild_name.clone(),
                is_self: ent.is_self,
                weapon_unique_name,
                weapon_name_fr,
                weapon_name_en,
                damage: ent.damage,
                heal: ent.heal,
                overhealed: ent.overhealed,
                taken_damage: ent.taken_damage,
                combat_seconds: player_secs,
                dps,
                hps,
                overheal_percent,
                damage_percentage,
                heal_percentage,
                taken_damage_percentage,
                spells,
            });
        }

        players.sort_by(|a, b| b.damage.cmp(&a.damage).then_with(|| b.heal.cmp(&a.heal)));
        (
            global_combat_secs,
            total_damage,
            total_heal,
            total_taken,
            players,
        )
    }
}
