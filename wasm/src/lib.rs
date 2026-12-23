//! The parser for web pages, without any binding generator.
//!
//! `alloc(n)` reserves n bytes for the page to copy the file into. `parse(ptr, n)`
//! takes that buffer over and returns 1, or 0 with an error message as the result.
//! `summary()` and `full()` then pick what `result_ptr()` and `result_len()` point
//! at: UTF-8 JSON. The page is single-threaded, so one replay is kept at a time.

use aoe3_parser::{analysis, fights, shipment, types::ReplayData};
use serde_json::json;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
struct State {
    replay: Option<ReplayData>,
    result: Vec<u8>,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr` must come from `alloc(len)` and must not be used again.
#[no_mangle]
pub unsafe extern "C" fn parse(ptr: *mut u8, len: usize) -> u32 {
    let file = Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len));
    STATE.with_borrow_mut(|s| match aoe3_parser::parse_bytes(&file) {
        Ok(replay) => {
            s.replay = Some(replay);
            1
        }
        Err(e) => {
            *s = State { replay: None, result: e.to_string().into_bytes() };
            0
        }
    })
}

/// What the demo page shows: everything but the raw orders.
#[no_mangle]
pub extern "C" fn summary() {
    STATE.with_borrow_mut(|s| {
        let Some(r) = &s.replay else { return };
        let players: Vec<_> = r.players.iter().map(|p| {
            let mut commands: BTreeMap<&str, u32> = BTreeMap::new();
            let mut ejected = 0;
            let mut minutes = vec![0u32; (r.duration_seconds / 60.0) as usize + 1];
            for a in r.actions.iter().filter(|a| a.player_slot_id == p.slot_id && !a.details.contains_key("sets_gather_point")) {
                *commands.entry(a.command_name.as_str()).or_default() += 1;
                // Control groups come in bursts and would drown the rest. Ejecting a garrison sends one command per unit.
                let repeat = a.command_id == 14 && a.time - ejected < 100;
                if a.command_id == 14 { ejected = a.time; }
                if a.command_id != 37 && !repeat {
                    minutes[(a.time / 60_000) as usize] += 1;
                }
            }
            let used = shipment::deck_used(r, p);
            // The game's ready-made decks are left out, unless one was played.
            let decks: Vec<_> = p.decks.iter().enumerate().filter(|&(i, d)| d.game_id != 1 || used == Some(i)).map(|(i, d)| {
                let cards = shipment::sorted_deck(&r.files, p.civ_id, &d.tech_ids, &d.card_names)
                    .map_or_else(|| d.card_names.clone(), |cards| cards.into_iter().map(|(_, name)| name).collect());
                json!({ "name": d.name, "cards": cards, "used": used == Some(i) })
            }).collect();
            // {name: {age, amount, limit}} of every card in these decks or sent, as they were in this build.
            let sent = r.actions.iter().filter(|a| a.player_slot_id == p.slot_id && a.command_id == 2)
                .filter_map(|a| a.details.get("card_name")?.as_str().map(str::to_string));
            let cards: BTreeMap<_, _> = p.decks.iter().flat_map(|d| d.card_names.clone()).chain(sent)
                .filter_map(|name| Some((name.to_ascii_lowercase(), r.files.card(p.civ_id, &name).or_else(|| r.files.added_card(&name))?))).collect();
            json!({
                "slot_id": p.slot_id, "name": p.name, "clan": p.clan, "civ": p.civ_name, "team_id": p.team_id,
                "color": p.color, "rating": p.rating, "home_city_level": p.homecity_level, "ai": p.is_ai,
                // No extra resources or units and no handicap, as in most games.
                "usual_start": r.starting_state.players.iter().any(|s| s.slot_id == p.slot_id && s.handicap == 1.0
                    && s.resources.food + s.resources.wood + s.resources.coin + s.resources.xp == 0.0 && (1..=7).contains(&s.population)),
                "starting_age": r.starting_state.players.iter().find(|s| s.slot_id == p.slot_id).map(|s| s.age),
                "resigned": p.resigned, "resign_time": p.resign_time, "dropped_out": r.resigns.iter().any(|q| q.slot_id == p.slot_id && q.dropped_out),
                "summary": analysis::player_summary(&r.actions, p.slot_id, r.duration_seconds),
                "build_order": analysis::build_order(&r.actions, p.slot_id, u32::MAX), "production": p.production,
                "commands": commands, "commands_per_minute": minutes, "decks": decks, "card_facts": cards,
            })
        }).collect();
        let start = &r.starting_state;
        // Orders with a place, for the animated map: [time, slot, x, z, kind, units, from x, from z],
        // where kind is 0 a move, 1 an attack-move. For a building placed: [time, slot, x, z, 2, name].
        // "From" is where the same units were last sent (or started); left out if that is unknown or they were far apart.
        let mut sent: HashMap<u32, (f64, f64)> = start.objects.iter().filter(|o| o.owner > 0).map(|o| (o.id, (o.x, o.z))).collect();
        let orders: Vec<_> = r.actions.iter().filter_map(|a| {
            let place = |key: &str| a.details.get(key).and_then(|v| v.as_f64()).filter(|&v| v >= 0.0);
            let kind = match a.command_id {
                0 if a.details.contains_key("sets_gather_point") => return None,
                0 => a.details.contains_key("attack_move") as u32,
                3 if a.details.get("placed").and_then(|v| v.as_bool()) == Some(false) => return None,
                3 => 2,
                67 => 1,
                _ => return None,
            };
            let (x, z) = (place("x")?, place("z")?);
            if kind == 2 {
                return Some(json!([a.time, a.player_slot_id, x, z, kind, a.details.get("proto_name")]));
            }
            let before: Vec<_> = a.selected_ids.iter().filter_map(|id| sent.insert(*id, (x, z))).collect();
            let n = before.len() as f64;
            let (fx, fz) = before.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
            let together = !before.is_empty() && before.iter().all(|p| (p.0 - fx).hypot(p.1 - fz) < 25.0);
            let round = |v: f64| (v * 10.0).round() / 10.0;
            Some(match together {
                true => json!([a.time, a.player_slot_id, x, z, kind, a.selected_ids.len(), round(fx), round(fz)]),
                false => json!([a.time, a.player_slot_id, x, z, kind, a.selected_ids.len()]),
            })
        }).collect();
        let treasure_orders: Vec<_> = r.actions.iter().filter_map(|a| {
            let id = a.details.get("target_entity_id")?.as_u64()?;
            start.treasures.iter().any(|t| t.id as u64 == id).then(|| json!([a.time, a.player_slot_id, id]))
        }).collect();
        let found = fights::find(r, true);
        let mut lost: BTreeMap<u32, usize> = BTreeMap::new();
        for l in &found.losses {
            *lost.entry(l.slot_id).or_default() += 1;
        }
        s.result = json!({
            "build": r.build_number, "settings": r.settings, "duration_seconds": r.duration_seconds,
            "resumed_at_ms": r.resumed_at_ms, "exact_cards": r.files.complete(), "warnings": r.warnings, "players": players, "chat": r.chat,
            "orders": orders, "treasure_orders": treasure_orders, "fights": found.fights, "lost": lost,
            "winner": analysis::detect_winner(&r.players, &r.resigns),
            "map": {
                "size_x": start.size_x, "size_z": start.size_z, "terrain": start.terrain, "objects": start.objects,
                "treasures": start.treasures, "trade_routes": start.trade_routes,
            },
        }).to_string().into_bytes();
    })
}

/// The whole parse, the same as `aoe3_parser --json`.
#[no_mangle]
pub extern "C" fn full() {
    STATE.with_borrow_mut(|s| {
        if let Some(r) = &s.replay {
            s.result = serde_json::to_vec(r).unwrap_or_default();
        }
    })
}

#[no_mangle]
pub extern "C" fn result_ptr() -> *const u8 {
    STATE.with_borrow(|s| s.result.as_ptr())
}

#[no_mangle]
pub extern "C" fn result_len() -> usize {
    STATE.with_borrow(|s| s.result.len())
}
