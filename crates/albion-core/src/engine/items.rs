//! Harvest, loot, market orders and mails.

use super::*;

#[derive(Debug, Deserialize)]
struct RawAuctionJson {
    #[serde(rename = "Id", default)]
    id: i64,
    #[serde(rename = "UnitPriceSilver", default)]
    unit_price_silver: i64,
    #[serde(rename = "TotalPriceSilver", default)]
    total_price_silver: i64,
    #[serde(rename = "Amount", default)]
    amount: i32,
    #[serde(rename = "ItemTypeId", default)]
    item_type_id: String,
    #[serde(rename = "QualityLevel", default)]
    quality_level: u8,
}

impl AnalyzerEngine {
    pub(super) fn handle_harvest(
        &mut self,
        item_id: i32,
        standard_amount: i32,
        collector_bonus: i32,
        premium_bonus: i32,
        now_ms: u64,
    ) {
        let total = (standard_amount + collector_bonus + premium_bonus).max(0);
        if total == 0 {
            return;
        }
        let item = self.catalog.item(item_id).cloned();
        let unique_name = item
            .as_ref()
            .map(|i| i.unique_name.clone())
            .unwrap_or_else(|| format!("ITEM_{item_id}"));
        let name_fr = item
            .as_ref()
            .map(|i| i.name_fr.clone())
            .unwrap_or_else(|| unique_name.clone());
        let name_en = item
            .as_ref()
            .map(|i| i.name_en.clone())
            .unwrap_or_else(|| unique_name.clone());
        let tier = item.as_ref().map(|i| i.tier).unwrap_or(0);
        let enchantment = item.as_ref().map(|i| i.enchantment).unwrap_or(0);

        let resource_kind = Self::classify_resource_kind(&unique_name);
        Self::add_gathering_kind_amount(&mut self.gathering_totals, resource_kind, total as i64);
        Self::add_gathering_kind_amount(
            &mut self.live_session_gathering_totals,
            resource_kind,
            total as i64,
        );

        self.gathering_totals.total_nodes += 1;
        self.gathering_totals.total_resources += total as i64;
        self.live_session_gathering_totals.total_nodes += 1;
        self.live_session_gathering_totals.total_resources += total as i64;

        if let Some(zone) = self.ensure_live_zone(now_ms) {
            zone.gathering_nodes += 1;
            zone.gathering_resources += total as i64;
        }

        let id = self.alloc_id();
        let entry = GatheringEntry {
            id,
            timestamp_ms: now_ms,
            item_index: item_id,
            unique_name,
            name_fr,
            name_en,
            resource_kind: resource_kind.into(),
            tier,
            enchantment,
            standard_amount,
            collector_bonus,
            premium_bonus,
            total_amount: total,
        };
        self.gathering_log.insert(0, entry.clone());
        if self.gathering_log.len() > MAX_GATHERING_LOG {
            self.gathering_log.truncate(MAX_GATHERING_LOG);
        }
        self.live_session_gathering_log.insert(0, entry);
        if self.live_session_gathering_log.len() > MAX_GATHERING_LOG {
            self.live_session_gathering_log.truncate(MAX_GATHERING_LOG);
        }
        self.dirty_history = true;
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn handle_loot_grabbed(
        &mut self,
        object_id: i64,
        looted_from_name: String,
        looted_by_name: String,
        is_silver: bool,
        mut item_index: i32,
        mut quantity: i32,
        now_ms: u64,
    ) {
        if !is_silver {
            if let Some(disc) = self.discovered_items.get(&object_id) {
                if item_index <= 0 {
                    item_index = disc.item_id;
                }
                if quantity <= 0 {
                    quantity = disc.quantity;
                }
            }
        }

        // The server repeats pickup notifications. Compared on the real source name, which the log
        // does not keep, so the same item taken from two players still counts twice.
        let pickup = Pickup {
            looted_by: looted_by_name.clone(),
            looted_from: looted_from_name.clone(),
            item_index,
            quantity,
            is_silver,
        };
        self.recent_pickups
            .retain(|(seen_ms, _)| now_ms.saturating_sub(*seen_ms) <= LOOT_DEDUP_WINDOW_MS);
        if self.recent_pickups.iter().any(|(_, seen)| *seen == pickup) {
            return;
        }
        self.recent_pickups.push((now_ms, pickup));

        // `@…` is a game text key (creature, chest); anything else can be a player's name.
        let looted_from_name = if looted_from_name.is_empty()
            || looted_from_name.starts_with('@')
            || self.is_party_or_self_name(&looted_from_name)
        {
            looted_from_name
        } else {
            OUTSIDE_GROUP.into()
        };

        let item = self.catalog.item(item_index);
        let unique_name = if is_silver {
            "SILVER".into()
        } else {
            item.map(|i| i.unique_name.clone())
                .unwrap_or_else(|| format!("ITEM_{item_index}"))
        };
        let name_fr = if is_silver {
            "Silver".into()
        } else {
            item.map(|i| i.name_fr.clone())
                .unwrap_or_else(|| unique_name.clone())
        };
        let name_en = if is_silver {
            "Silver".into()
        } else {
            item.map(|i| i.name_en.clone())
                .unwrap_or_else(|| unique_name.clone())
        };

        let id = self.alloc_id();
        let entry = LootLogEntry {
            id,
            timestamp_ms: now_ms,
            looted_by: looted_by_name,
            looted_from: looted_from_name,
            item_index,
            unique_name,
            name_fr,
            name_en,
            quantity: quantity.max(1),
            is_silver,
        };
        self.loot_log.insert(0, entry.clone());
        if self.loot_log.len() > MAX_LOOT_LOG {
            self.loot_log.truncate(MAX_LOOT_LOG);
        }
        self.live_session_loot_log.insert(0, entry);
        if self.live_session_loot_log.len() > MAX_LOOT_LOG {
            self.live_session_loot_log.truncate(MAX_LOOT_LOG);
        }
        self.dirty_history = true;
    }

    pub(super) fn handle_auction_entries(
        &mut self,
        is_requests: bool,
        raw_json_entries: &[String],
    ) {
        for raw_str in raw_json_entries {
            let Ok(parsed) = serde_json::from_str::<RawAuctionJson>(raw_str) else {
                continue;
            };
            let item_name_fr = self
                .catalog
                .item_by_unique_name(&parsed.item_type_id)
                .map(|i| i.name_fr.clone())
                .unwrap_or_else(|| parsed.item_type_id.clone());

            let unit_silver = FixPoint::from_raw(parsed.unit_price_silver).as_f64();
            let total_silver = if parsed.total_price_silver > 0 {
                FixPoint::from_raw(parsed.total_price_silver).as_f64()
            } else {
                unit_silver * (parsed.amount.max(1) as f64)
            };

            self.market_orders.insert(
                0,
                MarketOrderEntry {
                    id: parsed.id,
                    is_request: is_requests,
                    item_unique_name: parsed.item_type_id,
                    item_name_fr,
                    amount: parsed.amount.max(1),
                    unit_price_silver: unit_silver,
                    total_price_silver: total_silver,
                    quality_level: parsed.quality_level.max(1),
                },
            );
        }
        if self.market_orders.len() > MAX_MARKET_ENTRIES {
            self.market_orders.truncate(MAX_MARKET_ENTRIES);
        }
    }

    pub(super) fn handle_mail_response(&mut self, mail_id: i64, content: &str) {
        let parts: Vec<&str> = content.split('|').collect();
        if parts.len() < 4 {
            return;
        }
        // Live Albion market mail format: "QUANTITY|UNIQUE_ITEM_NAME|TOTAL_PRICE|UNIT_PRICE"
        // Legacy/simulation format: "UNIT_PRICE|TOTAL_PRICE|AMOUNT|ITEM_UNIQUE_NAME"
        let (unit_raw, total_raw, amount, unique_name) = match (
            parts[0].trim().parse::<i32>(),
            parts[1].trim(),
            parts[2].trim().parse::<i64>(),
            parts[3].trim().parse::<i64>(),
        ) {
            (Ok(qty), item, Ok(total), Ok(unit))
                if qty > 0 && item.bytes().any(|b| b.is_ascii_alphabetic()) =>
            {
                (unit, total, qty, item.to_string())
            }
            _ => (
                parts[0].trim().parse::<i64>().unwrap_or(0),
                parts[1].trim().parse::<i64>().unwrap_or(0),
                parts[2].trim().parse::<i32>().unwrap_or(1).max(1),
                parts[3].trim().to_string(),
            ),
        };
        let item_name_fr = self
            .catalog
            .item_by_unique_name(&unique_name)
            .map(|i| i.name_fr.clone())
            .unwrap_or_else(|| unique_name.clone());

        self.mail_notifications.insert(
            0,
            MailNotificationEntry {
                mail_id,
                item_unique_name: unique_name,
                item_name_fr,
                amount,
                unit_price_silver: FixPoint::from_raw(unit_raw).as_f64(),
                total_price_silver: FixPoint::from_raw(total_raw).as_f64(),
            },
        );
        if self.mail_notifications.len() > MAX_MARKET_ENTRIES {
            self.mail_notifications.truncate(MAX_MARKET_ENTRIES);
        }
    }

    pub(super) fn classify_resource_kind(unique_name: &str) -> &'static str {
        if unique_name.contains("WOOD") {
            "wood"
        } else if unique_name.contains("ORE") {
            "ore"
        } else if unique_name.contains("FIBER") {
            "fiber"
        } else if unique_name.contains("HIDE") {
            "hide"
        } else if unique_name.contains("ROCK") {
            "rock"
        } else if unique_name.contains("FISH") {
            "fish"
        } else {
            "other"
        }
    }

    pub(super) fn add_gathering_kind_amount(totals: &mut GatheringTotals, kind: &str, delta: i64) {
        match kind {
            "wood" => totals.wood = (totals.wood + delta).max(0),
            "ore" => totals.ore = (totals.ore + delta).max(0),
            "fiber" => totals.fiber = (totals.fiber + delta).max(0),
            "hide" => totals.hide = (totals.hide + delta).max(0),
            "rock" => totals.rock = (totals.rock + delta).max(0),
            "fish" => totals.fish = (totals.fish + delta).max(0),
            _ => {}
        }
    }

    pub(super) fn refresh_gathering_list(
        catalog: &Catalog,
        entries: &mut [GatheringEntry],
        totals: &mut GatheringTotals,
    ) {
        for g in entries.iter_mut() {
            if let Some(item) = catalog.item(g.item_index) {
                let prev_kind = g.resource_kind.clone();
                let new_kind = Self::classify_resource_kind(&item.unique_name);
                let amt = g.total_amount.max(0) as i64;
                if prev_kind != new_kind && amt > 0 {
                    Self::add_gathering_kind_amount(totals, &prev_kind, -amt);
                    Self::add_gathering_kind_amount(totals, new_kind, amt);
                }
                g.unique_name = item.unique_name.clone();
                g.name_fr = item.name_fr.clone();
                g.name_en = item.name_en.clone();
                g.resource_kind = new_kind.to_string();
                g.tier = item.tier;
                g.enchantment = item.enchantment;
            }
        }
    }

    /// Clears the gathering totals and harvest event log.
    pub fn clear_gathering(&mut self) {
        self.gathering_totals = GatheringTotals::default();
        self.gathering_log.clear();
        self.live_session_gathering_totals = GatheringTotals::default();
        self.live_session_gathering_log.clear();
        self.dirty_history = true;
    }

    /// Clears the party loot history log.
    pub fn clear_loot(&mut self) {
        self.loot_log.clear();
        self.live_session_loot_log.clear();
        self.dirty_history = true;
    }

    /// Clears captured market orders, mail, and trade transactions.
    pub fn clear_market_data(&mut self) {
        self.market_orders.clear();
        self.mail_notifications.clear();
        self.trades.clear();
        self.live_session_trades.clear();
    }

    /// Exports the loot log as a RFC-4180 CSV string.
    pub fn export_loot_csv(&self) -> String {
        let mut out =
            String::from("timestamp_ms,looted_by,looted_from,unique_name,name_fr,quantity\n");
        for row in &self.loot_log {
            out.push_str(&format!(
                "{},{},{},{},{},{}\n",
                row.timestamp_ms,
                csv_text(&row.looted_by),
                csv_text(&row.looted_from),
                csv_text(&row.unique_name),
                csv_text(&row.name_fr),
                row.quantity
            ));
        }
        out
    }
}

/// A quoted CSV cell. The names come from the network: one that starts like a formula gets an
/// apostrophe, so that a spreadsheet shows it instead of running it.
fn csv_text(value: &str) -> String {
    let guard = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{guard}{}\"", value.replace('"', "\"\""))
}
