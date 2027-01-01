//! Who is who: the local player, the group, and the equipment they are seen with.

use super::*;

impl AnalyzerEngine {
    pub(super) fn is_placeholder_player_name(name: &str) -> bool {
        let trimmed = name.trim();
        trimmed.is_empty()
            || trimmed == "PA"
            || trimmed.starts_with("Joueur #")
            || trimmed.starts_with("En attente")
    }

    pub(super) fn session_combat_key(object_id: i64, guid: Guid16) -> String {
        if guid != Guid16::default() {
            guid.to_uuid_string()
        } else {
            format!("id:{object_id}")
        }
    }

    pub(super) fn merge_internal_entity(dst: &mut InternalEntity, src: InternalEntity) {
        if dst.guid == Guid16::default() && src.guid != Guid16::default() {
            dst.guid = src.guid;
        }
        if Self::is_placeholder_player_name(&dst.name)
            && !Self::is_placeholder_player_name(&src.name)
        {
            dst.name = src.name;
        }
        if dst.guild_name.is_empty() && !src.guild_name.is_empty() {
            dst.guild_name = src.guild_name;
        }
        dst.is_party |= src.is_party;
        dst.is_self |= src.is_self;
        if dst.equipment == CharacterEquipment::default()
            && src.equipment != CharacterEquipment::default()
        {
            dst.equipment = src.equipment;
            dst.weapon_specificity = src.weapon_specificity;
        } else if src.equipment.main_hand > 0
            && (dst.equipment.main_hand == 0 || src.weapon_specificity > dst.weapon_specificity)
        {
            dst.equipment.main_hand = src.equipment.main_hand;
            dst.weapon_specificity = src.weapon_specificity;
        }
        dst.damage += src.damage;
        dst.heal += src.heal;
        dst.overhealed += src.overhealed;
        dst.taken_damage += src.taken_damage;
        dst.first_combat_ms = match (dst.first_combat_ms, src.first_combat_ms) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        dst.last_combat_ms = match (dst.last_combat_ms, src.last_combat_ms) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        for (sp_idx, acc) in src.spells {
            let entry = dst.spells.entry(sp_idx).or_default();
            entry.ticks += acc.ticks;
            entry.damage += acc.damage;
            entry.heal += acc.heal;
            entry.overhealed += acc.overhealed;
        }
    }

    /// Forgets the group: from here on, only the local player is measured.
    pub(super) fn leave_party(&mut self) {
        self.party_guids.clear();
        for ent in self.entities.values_mut() {
            ent.is_party = ent.is_self;
        }
    }

    /// The server hands an object id out again after a zone change. When `guid` shows up under an id
    /// still held by someone else, that holder moves to an unused negative id until seen again.
    pub(super) fn release_reused_object_id(&mut self, object_id: i64, guid: Guid16) {
        let held_by_another = self.entities.get(&object_id).is_some_and(|holder| {
            guid != Guid16::default() && holder.guid != Guid16::default() && holder.guid != guid
        });
        if !held_by_another {
            return;
        }
        let lowest_id = self.entities.keys().next().copied().unwrap_or(0);
        let parked_id = lowest_id.min(0) - 1;
        self.migrate_entity_id(object_id, parked_id);
        if self.local_player.object_id == object_id {
            self.local_player.object_id = parked_id;
        }
    }

    pub(super) fn migrate_entity_id(&mut self, old_id: i64, new_id: i64) {
        if old_id == 0 || new_id == 0 || old_id == new_id {
            return;
        }
        if let Some(mut old_ent) = self.entities.remove(&old_id) {
            old_ent.object_id = new_id;
            if let Some(new_ent) = self.entities.get_mut(&new_id) {
                Self::merge_internal_entity(new_ent, old_ent);
            } else {
                self.entities.insert(new_id, old_ent);
            }
        }
        if let Some(hp) = self.last_player_health.remove(&old_id) {
            self.last_player_health.entry(new_id).or_insert(hp);
        }
        for mapped in self.guid_to_object_id.values_mut() {
            if *mapped == old_id {
                *mapped = new_id;
            }
        }
        let old_sc_key = format!("id:{old_id}");
        if let Some(mut old_sc) = self.live_session_combat.remove(&old_sc_key) {
            let target_guid = self
                .entities
                .get(&new_id)
                .map(|e| e.guid)
                .unwrap_or(old_sc.guid);
            old_sc.object_id = new_id;
            let target_key = Self::session_combat_key(new_id, target_guid);
            if let Some(dst) = self.live_session_combat.get_mut(&target_key) {
                Self::merge_internal_entity(dst, old_sc);
            } else {
                self.live_session_combat.insert(target_key, old_sc);
            }
        }
    }

    pub(super) fn deduplicate_self_and_guid(&mut self, keep_object_id: i64, self_guid: Guid16) {
        let dup_ids: Vec<i64> = self
            .entities
            .iter()
            .filter_map(|(&id, ent)| {
                let same_guid = self_guid != Guid16::default() && ent.guid == self_guid;
                (id != keep_object_id && (ent.is_self || same_guid)).then_some(id)
            })
            .collect();
        for old_id in dup_ids {
            self.migrate_entity_id(old_id, keep_object_id);
        }
        for ent in self.entities.values_mut() {
            ent.is_self = ent.object_id == keep_object_id && keep_object_id != 0;
            if ent.is_self {
                ent.is_party = true;
            }
        }
    }

    pub(super) fn migrate_local_player_id(&mut self, new_object_id: i64) {
        if new_object_id == 0 {
            return;
        }
        let old_id = self.local_player.object_id;
        if old_id != 0 && old_id != new_object_id {
            self.migrate_entity_id(old_id, new_object_id);
        }
        self.local_player.object_id = new_object_id;
        let self_guid = self.local_player_guid;
        self.deduplicate_self_and_guid(new_object_id, self_guid);
        self.awaiting_cluster_respawn = false;

        let username_fallback = if !Self::is_placeholder_player_name(&self.local_player.username) {
            Some(self.local_player.username.clone())
        } else {
            None
        };

        let (guid_found, name_to_adopt, guild_to_adopt) = {
            let ent = self.ensure_entity(new_object_id);
            ent.is_self = true;
            ent.is_party = true;
            if ent.guid == Guid16::default() && self_guid != Guid16::default() {
                ent.guid = self_guid;
            }
            if !Self::is_placeholder_player_name(&ent.name) {
                (
                    ent.guid,
                    Some(ent.name.clone()),
                    Some(ent.guild_name.clone()),
                )
            } else {
                if let Some(fallback_name) = username_fallback {
                    ent.name = fallback_name;
                }
                (ent.guid, None, None)
            }
        };

        if self.local_player_guid == Guid16::default() && guid_found != Guid16::default() {
            self.local_player_guid = guid_found;
        }
        if let (Some(name), Some(guild)) = (name_to_adopt, guild_to_adopt) {
            self.local_player.username = name.clone();
            if !guild.is_empty() {
                self.local_player.guild_name = guild;
            }
            if self.local_player_guid != Guid16::default() {
                self.party_guids.insert(self.local_player_guid, name);
            }
        } else if self.local_player.username.starts_with("En attente") {
            self.local_player.username = format!("Joueur #{new_object_id}");
        }
        if self.local_player_guid != Guid16::default() {
            self.guid_to_object_id
                .insert(self.local_player_guid, new_object_id);
        }
        if let Some((p_equip, p_spells)) =
            self.take_valid_pending_equipment(new_object_id, self.last_now_ms)
        {
            self.apply_pending_to_entity(new_object_id, p_equip, p_spells);
        } else if self.local_player_guid != Guid16::default() {
            let cached = self
                .last_known_equipment
                .get(&self.local_player_guid)
                .cloned();
            if let (Some((equip, spec)), Some(ent)) =
                (cached, self.entities.get_mut(&new_object_id))
            {
                if ent.equipment == CharacterEquipment::default() {
                    ent.equipment = equip;
                    ent.weapon_specificity = spec;
                }
            }
        }
        self.remember_entity_equipment(new_object_id);
        self.sync_live_combat_entity(new_object_id);
    }

    pub(super) fn prune_stale_pending_equipment(&mut self, now_ms: u64) {
        self.pending_equipment
            .retain(|_, (_, _, ts)| now_ms.saturating_sub(*ts) <= 30_000);
    }

    pub(super) fn take_valid_pending_equipment(
        &mut self,
        object_id: i64,
        now_ms: u64,
    ) -> Option<(CharacterEquipment, Vec<i32>)> {
        let (equip, spells, ts) = self.pending_equipment.remove(&object_id)?;
        if now_ms.saturating_sub(ts) <= 30_000 {
            Some((equip, spells))
        } else {
            None
        }
    }

    pub(super) fn apply_pending_to_entity(
        &mut self,
        object_id: i64,
        equipment: CharacterEquipment,
        equipped_spells: Vec<i32>,
    ) {
        let best_from_spells = self
            .catalog
            .infer_best_weapon_from_spells(&equipped_spells)
            .map(|(w, s)| (w.index, s));
        if let Some(ent) = self.entities.get_mut(&object_id) {
            if equipment != CharacterEquipment::default() {
                if equipment.main_hand > 0 {
                    ent.equipment = equipment;
                    ent.weapon_specificity = 4;
                } else {
                    let prev_mh = ent.equipment.main_hand;
                    let prev_spec = ent.weapon_specificity;
                    ent.equipment = equipment;
                    if let Some((w_idx, spec)) = best_from_spells {
                        ent.equipment.main_hand = w_idx;
                        ent.weapon_specificity = spec;
                    } else if prev_mh > 0 && prev_spec > 0 && prev_spec < 4 {
                        ent.equipment.main_hand = prev_mh;
                        ent.weapon_specificity = prev_spec;
                    }
                }
            } else if ent.weapon_specificity < 4 {
                if let Some((w_idx, spec)) = best_from_spells {
                    if spec > ent.weapon_specificity {
                        ent.equipment.main_hand = w_idx;
                        ent.weapon_specificity = spec;
                    }
                }
            }
        }
    }

    pub(super) fn apply_equipment_update_to_entity(
        &mut self,
        object_id: i64,
        equipment: CharacterEquipment,
        equipped_spells: &[i32],
    ) {
        let best_from_spells = self
            .catalog
            .infer_best_weapon_from_spells(equipped_spells)
            .map(|(w, s)| (w.index, s));
        let mut is_tracked = false;
        if let Some(ent) = self.entities.get_mut(&object_id) {
            let prev_mh = ent.equipment.main_hand;
            let prev_spec = ent.weapon_specificity;
            if equipment != CharacterEquipment::default() {
                ent.equipment = equipment;
                if ent.equipment.main_hand > 0 {
                    ent.weapon_specificity = 4;
                } else if let Some((w_idx, spec)) = best_from_spells {
                    ent.equipment.main_hand = w_idx;
                    ent.weapon_specificity = spec;
                } else if prev_mh > 0
                    && prev_spec > 0
                    && prev_spec < 4
                    && equipped_spells.is_empty()
                {
                    ent.equipment.main_hand = prev_mh;
                    ent.weapon_specificity = prev_spec;
                } else {
                    ent.weapon_specificity = 0;
                }
            } else if ent.weapon_specificity < 4 {
                if let Some((w_idx, spec)) = best_from_spells {
                    if spec > ent.weapon_specificity {
                        ent.equipment.main_hand = w_idx;
                        ent.weapon_specificity = spec;
                    }
                }
            }
            is_tracked = ent.is_party || ent.is_self;
        }
        if is_tracked {
            self.remember_entity_equipment(object_id);
            self.sync_live_combat_entity(object_id);
        }
    }

    pub(super) fn remember_entity_equipment(&mut self, object_id: i64) {
        if let Some(ent) = self.entities.get(&object_id) {
            if (ent.is_party || ent.is_self)
                && ent.guid != Guid16::default()
                && ent.equipment != CharacterEquipment::default()
            {
                self.last_known_equipment
                    .insert(ent.guid, (ent.equipment.clone(), ent.weapon_specificity));
            }
        }
    }

    pub(super) fn sync_live_combat_entity(&mut self, object_id: i64) {
        let Some(src) = self.entities.get(&object_id) else {
            return;
        };
        if !src.is_party && !src.is_self {
            return;
        }
        let guid = src.guid;
        let name = src.name.clone();
        let guild_name = src.guild_name.clone();
        let is_party = src.is_party;
        let is_self = src.is_self;
        let main_hand = src.equipment.main_hand;
        let weapon_specificity = src.weapon_specificity;

        let target_key = Self::session_combat_key(object_id, guid);
        if guid != Guid16::default() {
            let legacy_key = format!("id:{object_id}");
            if let Some(mut legacy_ent) = self.live_session_combat.remove(&legacy_key) {
                legacy_ent.guid = guid;
                if let Some(existing) = self.live_session_combat.get_mut(&target_key) {
                    Self::merge_internal_entity(existing, legacy_ent);
                } else {
                    self.live_session_combat
                        .insert(target_key.clone(), legacy_ent);
                }
            }
        }
        if let Some(dst) = self.live_session_combat.get_mut(&target_key) {
            dst.object_id = object_id;
            if guid != Guid16::default() {
                dst.guid = guid;
            }
            if !Self::is_placeholder_player_name(&name) {
                dst.name = name;
            }
            if !guild_name.is_empty() {
                dst.guild_name = guild_name;
            }
            dst.is_party |= is_party;
            dst.is_self |= is_self;
            if main_hand > 0
                && (dst.equipment.main_hand == 0 || weapon_specificity >= dst.weapon_specificity)
            {
                dst.equipment.main_hand = main_hand;
                dst.weapon_specificity = weapon_specificity;
            }
        }
    }

    #[inline]
    pub(super) fn is_local_object(&self, object_id: i64) -> bool {
        self.local_player.object_id != 0
            && (object_id == 0 || object_id == self.local_player.object_id)
    }

    pub(super) fn is_party_or_self_name(&self, name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        if !self.local_player.username.is_empty()
            && name.eq_ignore_ascii_case(&self.local_player.username)
        {
            return true;
        }
        if self
            .party_guids
            .values()
            .any(|member| !member.is_empty() && member.eq_ignore_ascii_case(name))
        {
            return true;
        }
        self.entities.values().any(|ent| {
            (ent.is_party || ent.is_self)
                && !ent.name.is_empty()
                && ent.name.eq_ignore_ascii_case(name)
        })
    }

    pub(super) fn ensure_entity(&mut self, object_id: i64) -> &mut InternalEntity {
        let is_self = object_id != 0 && object_id == self.local_player.object_id;
        self.entities
            .entry(object_id)
            .or_insert_with(|| InternalEntity {
                object_id,
                guid: Guid16::default(),
                name: if is_self {
                    self.local_player.username.clone()
                } else {
                    format!("Joueur #{object_id}")
                },
                guild_name: String::new(),
                is_party: is_self,
                is_self,
                equipment: CharacterEquipment::default(),
                weapon_specificity: 0,
                damage: 0,
                heal: 0,
                overhealed: 0,
                taken_damage: 0,
                first_combat_ms: None,
                last_combat_ms: None,
                spells: BTreeMap::new(),
            })
    }
}
