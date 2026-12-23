use crate::types::*;
use std::collections::{HashMap, HashSet};

pub fn format_time(seconds: f64) -> String {
    let total_secs = seconds as u64;
    let s = total_secs % 60;
    let m = (total_secs / 60) % 60;
    let h = total_secs / 3600;
    if h > 0 {
        format!("{}h {:02}m {:02}s", h, m, s)
    } else {
        format!("{}m {:02}s", m, s)
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct BuildOrderEntry {
    pub time: u32,
    pub time_str: String,
    pub action: String,
    pub name: String,
    /// Units ordered at once: 5 with shift held, else 1.
    pub count: u64,
    /// For a building: whether it was placed. None if that is not known, and for all else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placed: Option<bool>,
    /// What became of the order, if it is known: `placed`, `not_paid`, `blocked`, `limit_reached`, `no_socket` or `not_carried_out`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build_result: Option<String>,
    /// When construction began and ended, if that is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub begun_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_ms: Option<u64>,
}

pub fn build_order(actions: &[GameAction], player_slot_id: u32, max_time_ms: u32) -> Vec<BuildOrderEntry> {
    let mut bo: Vec<BuildOrderEntry> = Vec::new();
    for a in actions {
        if a.player_slot_id != player_slot_id { continue; }
        if a.time > max_time_ms { break; }

        let (action, name) = match a.command_id {
            1 => ("research", get_detail_str(&a.details, "tech_name")),
            2 => match get_detail_u64_opt(&a.details, "card_index") {
                Some(index) => {
                    let card = get_detail_str(&a.details, "card_name");
                    ("shipment", if card.is_empty() { format!("card #{}", index) } else { card })
                }
                None => ("train", get_detail_str(&a.details, "proto_name")),
            },
            3 => ("build", get_detail_str(&a.details, "proto_name")),
            13 => ("market", format!(
                "{} {} {}",
                get_detail_str(&a.details, "action"),
                get_detail_u64(&a.details, "amount"),
                get_detail_str(&a.details, "resource_name"),
            )),
            // Clicks on the same socket shortly after each other are for one Trading Post.
            79 if repeats_socket(actions, a) => continue,
            79 => ("build", "TradingPost".to_string()),
            71 => ("livestock", format!("sell livestock for {}", get_detail_str(&a.details, "resource_name"))),
            _ => continue,
        };
        let repeat = matches!(a.command_id, 1 | 2) && action != "train"
            && bo.iter().rev().take_while(|e| a.time - e.time < REPEAT_CLICK_MS).any(|e| e.action == action && e.name == name);
        if repeat { continue; }
        bo.push(BuildOrderEntry {
            time: a.time,
            time_str: format_time(a.time as f64 / 1000.0),
            action: action.into(),
            name,
            count: a.details.get("count").and_then(|v| v.as_u64()).filter(|_| action == "train").unwrap_or(1),
            placed: a.details.get("placed").and_then(|v| v.as_bool()),
            build_result: a.details.get("build_result").and_then(|v| v.as_str()).map(String::from),
            begun_ms: get_detail_u64_opt(&a.details, "begun_ms"),
            finished_ms: get_detail_u64_opt(&a.details, "finished_ms"),
        });
    }
    bo
}

/// The same research or shipment ordered again this soon is another click on the
/// same button. Replays record orders, whether or not they succeed.
const REPEAT_CLICK_MS: u32 = 3000;

#[derive(Debug, Clone, serde::Serialize)]
pub struct ShipmentEntry {
    pub time: u32,
    pub time_str: String,
    pub card: String,
    pub cancelled: bool,
    /// When it arrived, if a checksum proves it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_ms: Option<u32>,
}

/// Shipments in the order they were sent. A cancel names the card, so it marks
/// the latest one sent that is still standing.
fn shipments(player_actions: &[&GameAction]) -> Vec<ShipmentEntry> {
    let mut sent: Vec<(u64, ShipmentEntry)> = Vec::new();
    for a in player_actions {
        let Some(index) = get_detail_u64_opt(&a.details, "card_index") else { continue };
        match a.command_id {
            2 => {
                let mut card = get_detail_str(&a.details, "card_name");
                if card.is_empty() {
                    let kind = if a.details.contains_key("federal_card") { "federal card" } else { "card" };
                    card = format!("{kind} #{index}");
                }
                // Extra clicks before the game reacts are recorded too.
                let done_ms = get_detail_u64_opt(&a.details, "done_ms").map(|ms| ms as u32);
                if let Some((_, s)) = sent.iter_mut().rev().find(|(i, _)| *i == index).filter(|(_, s)| !s.cancelled && a.time - s.time < REPEAT_CLICK_MS) {
                    s.done_ms = s.done_ms.or(done_ms);
                    continue;
                }
                let time_str = format_time(a.time as f64 / 1000.0);
                sent.push((index, ShipmentEntry { time: a.time, time_str, card, cancelled: false, done_ms }));
            }
            14 => {
                if let Some((_, s)) = sent.iter_mut().rev().find(|(i, s)| *i == index && !s.cancelled) {
                    s.cancelled = true;
                }
            }
            _ => {}
        }
    }
    sent.into_iter().map(|(_, s)| s).collect()
}

/// Whether the same player ordered a Trading Post on the same socket just before.
fn repeats_socket(actions: &[GameAction], order: &GameAction) -> bool {
    let end = actions.partition_point(|a| a.time <= order.time);
    actions[..end].iter().rev().take_while(|a| order.time - a.time < REPEAT_CLICK_MS)
        .skip_while(|a| !std::ptr::eq(*a, order)).skip(1)
        .any(|a| a.command_id == 79 && a.player_slot_id == order.player_slot_id && a.selected_ids == order.selected_ids)
}

/// An order about resources that is neither training, building, research, shipment nor trade.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OtherOrder {
    pub time: u32,
    /// The command.
    pub order: String,
    /// The resource, for a trade route the one its Trading Posts will receive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<i64>,
    /// Who gets a tribute.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<u64>,
}

fn other_orders(player_actions: &[&GameAction]) -> Vec<OtherOrder> {
    let mut list: Vec<OtherOrder> = Vec::new();
    for a in player_actions.iter().filter(|a| matches!(a.command_id, 19 | 48 | 57 | 64 | 80)) {
        let text = |key: &str| a.details.get(key).and_then(|v| v.as_str()).map(String::from);
        let order = OtherOrder {
            time: a.time,
            order: a.command_name.to_string(),
            resource: text("resource_name").or_else(|| text("crate_proto_name")),
            amount: a.details.get("amount").and_then(|v| v.as_f64()).map(|v| v.round() as i64),
            to: get_detail_u64_opt(&a.details, "recipient_slot"),
        };
        // A trade route sends one command per selected Trading Post.
        let repeat = a.command_id == 57 && list.iter().rev().any(|o| o.order == order.order && o.resource == order.resource && a.time - o.time < REPEAT_CLICK_MS);
        if !repeat { list.push(order); }
    }
    list
}

/// One animal sold.
#[derive(Debug, Clone, serde::Serialize)]
pub struct LivestockSale {
    pub time: u32,
    pub resource: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CalledUnit {
    pub time: u32,
    pub name: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PlayerSummary {
    pub total_actions: usize,
    pub apm: f64,
    pub researches: Vec<HashMap<String, serde_json::Value>>,
    pub age_ups: Vec<HashMap<String, serde_json::Value>>,
    pub trained: HashMap<String, u32>,
    pub built: HashMap<String, u32>,
    pub shipments: Vec<ShipmentEntry>,
    pub market_trades: Vec<HashMap<String, serde_json::Value>>,
    pub livestock_sales: Vec<LivestockSale>,
    /// Units that came by themselves after an ability, such as Minutemen: the time and the unit, not how many.
    pub called_units: Vec<CalledUnit>,
    pub other_orders: Vec<OtherOrder>,
}

pub fn player_summary(actions: &[GameAction], player_slot_id: u32, duration_seconds: f64) -> PlayerSummary {
    let pa: Vec<&GameAction> = actions.iter()
        .filter(|a| a.player_slot_id == player_slot_id)
        .collect();
    let minutes = duration_seconds / 60.0;
    // A gather point click is recorded twice, as cmd 4 and cmd 0.
    let clicks = pa.iter().filter(|a| !a.details.contains_key("sets_gather_point")).count();
    let apm = if minutes > 0.0 { (clicks as f64 / minutes * 10.0).round() / 10.0 } else { 0.0 };

    // Researches (deduplicated within 2s windows)
    let mut researches: Vec<HashMap<String, serde_json::Value>> = Vec::new();
    let mut seen: HashMap<(u64, u32), usize> = HashMap::new();
    for a in &pa {
        if a.command_id == 1 {
            if let Some(tid) = get_detail_u64_opt(&a.details, "tech_id") {
                let key = (tid, a.time / 2000);
                if let std::collections::hash_map::Entry::Vacant(new) = seen.entry(key) {
                    new.insert(researches.len());
                    let mut entry = HashMap::new();
                    entry.insert("time".into(), serde_json::json!(a.time));
                    entry.insert("time_str".into(), serde_json::json!(format_time(a.time as f64 / 1000.0)));
                    entry.insert("tech_id".into(), serde_json::json!(tid));
                    entry.insert("tech_name".into(), serde_json::json!(get_detail_str(&a.details, "tech_name")));
                    if let Some(ms) = a.details.get("research_ms") {
                        entry.insert("research_ms".into(), ms.clone());
                    }
                    if a.details.contains_key("reaches_ages") || a.details.contains_key("revolution") {
                        entry.insert("ages".into(), a.details.get("reaches_ages").cloned().unwrap_or(serde_json::json!([])));
                    }
                    researches.push(entry);
                }
                if let Some(ms) = a.details.get("done_ms") {
                    researches[seen[&key]].insert("done_ms".into(), ms.clone());
                }
            }
        }
    }

    // Age-ups and revolutions, from the technology's own entry in the game's data
    let mut age_ups = Vec::new();
    for r in researches.iter().filter(|r| r.contains_key("ages")) {
        let name = r["tech_name"].as_str().unwrap_or("");
        let ages: Vec<&str> = r["ages"].as_array().into_iter().flatten()
            .filter_map(|a| crate::lookup::AGE_MAP.get(&(a.as_u64()? as u32).checked_sub(1)?).copied()).collect();
        let mut entry = r.clone();
        entry.insert("age".into(), serde_json::json!(if ages.is_empty() { name.to_string() } else { format!("{} ({})", ages.join(" and "), name) }));
        age_ups.push(entry);
    }

    // Units trained / buildings built
    let mut train_counts: HashMap<String, u32> = HashMap::new();
    let mut build_counts: HashMap<String, u32> = HashMap::new();
    for a in &pa {
        if matches!(a.command_id, 2 | 3) {
            if let Some(pid) = get_detail_u64_opt(&a.details, "proto_id") {
                if pid != 0xFFFFFFFF {
                    let name = get_detail_str(&a.details, "proto_name");
                    let name = if name.is_empty() { format!("proto_{}", pid) } else { name };
                    let count = get_detail_u64_opt(&a.details, "count").unwrap_or(1) as u32;
                    let counts = if a.command_id == 3 { &mut build_counts } else { &mut train_counts };
                    *counts.entry(name).or_insert(0) += count;
                }
            }
        }
    }

    // Market trades
    let mut market_trades = Vec::new();
    for a in &pa {
        if a.command_id == 13 {
            let mut entry = HashMap::new();
            entry.insert("time".into(), serde_json::json!(a.time));
            entry.insert("time_str".into(), serde_json::json!(format_time(a.time as f64 / 1000.0)));
            entry.insert("action".into(), serde_json::json!(get_detail_str(&a.details, "action")));
            entry.insert("resource".into(), serde_json::json!(get_detail_str(&a.details, "resource_name")));
            entry.insert("amount".into(), a.details.get("amount").cloned().unwrap_or(serde_json::json!(0)));
            market_trades.push(entry);
        }
    }

    PlayerSummary {
        total_actions: pa.len(),
        apm,
        researches,
        age_ups,
        trained: train_counts,
        built: build_counts,
        shipments: shipments(&pa),
        market_trades,
        called_units: pa.iter().filter(|a| a.command_id == 63)
            .map(|a| CalledUnit { time: a.time, name: get_detail_str(&a.details, "proto_name") }).collect(),
        other_orders: other_orders(&pa),
        livestock_sales: pa.iter().filter(|a| a.command_id == 71)
            .map(|a| LivestockSale { time: a.time, resource: get_detail_str(&a.details, "resource_name") }).collect(),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct WinnerInfo {
    pub slot_id: Option<u32>,
    pub name: Option<String>,
    pub team_id: Option<u32>,
    pub team_name: Option<String>,
    pub surviving_players: Option<Vec<HashMap<String, serde_json::Value>>>,
    pub method: String,
}

pub fn detect_winner(players: &[Player], resigns: &[Resign]) -> Option<WinnerInfo> {
    if resigns.is_empty() || players.len() < 2 {
        return None;
    }
    let resigned_slots: HashSet<u32> = resigns.iter().map(|r| r.slot_id).collect();

    // 1v1
    if players.len() == 2 {
        for p in players {
            if !resigned_slots.contains(&p.slot_id) {
                return Some(WinnerInfo {
                    slot_id: Some(p.slot_id),
                    name: Some(p.name.clone()),
                    team_id: None,
                    team_name: None,
                    surviving_players: None,
                    method: "opponent_resigned".into(),
                });
            }
        }
    }

    // Team games
    let mut team_map: HashMap<i32, Vec<&Player>> = HashMap::new();
    for p in players {
        if p.team_id >= 0 {
            team_map.entry(p.team_id).or_default().push(p);
        }
    }
    // Only a winner if exactly one team still has a player who has not resigned.
    let mut standing = team_map.iter()
        .filter(|(_, members)| members.iter().any(|m| !resigned_slots.contains(&m.slot_id)));
    if let (Some((team_id, members)), None) = (standing.next(), standing.next()) {
        if team_map.len() > 1 {
            let surviving: Vec<HashMap<String, serde_json::Value>> = members.iter()
                .filter(|m| !resigned_slots.contains(&m.slot_id))
                .map(|m| {
                    let mut h = HashMap::new();
                    h.insert("slot_id".into(), serde_json::json!(m.slot_id));
                    h.insert("name".into(), serde_json::json!(m.name));
                    h
                })
                .collect();
            return Some(WinnerInfo {
                slot_id: None,
                name: None,
                team_id: Some(*team_id as u32),
                team_name: Some(members[0].team_name.clone()),
                surviving_players: Some(surviving),
                method: "opponents_resigned".into(),
            });
        }
    }

    None
}

fn get_detail_str(d: &HashMap<String, serde_json::Value>, key: &str) -> String {
    d.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn get_detail_u64(d: &HashMap<String, serde_json::Value>, key: &str) -> u64 {
    d.get(key).and_then(|v| v.as_u64()).unwrap_or(0)
}

fn get_detail_u64_opt(d: &HashMap<String, serde_json::Value>, key: &str) -> Option<u64> {
    d.get(key).and_then(|v| v.as_u64())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(slot_id: u32, team_id: i32) -> Player {
        Player { slot_id, team_id, ..Default::default() }
    }

    fn resigned(slots: &[u32]) -> Vec<Resign> {
        slots.iter().map(|&slot_id| Resign { slot_id, time: 0, dropped_out: false }).collect()
    }

    #[test]
    fn team_wins_only_when_every_opponent_resigned() {
        let players = [player(1, 1), player(2, 1), player(3, 2), player(4, 2)];
        assert!(detect_winner(&players, &resigned(&[1])).is_none());
        assert_eq!(detect_winner(&players, &resigned(&[1, 2])).unwrap().team_id, Some(2));
    }

    #[test]
    fn one_v_one_winner_is_the_player_who_stayed() {
        let players = [player(1, 1), player(2, 2)];
        assert_eq!(detect_winner(&players, &resigned(&[1])).unwrap().slot_id, Some(2));
    }
}
