//! Reads from checksum 6 what a trade route paid: when, to whom, which resource and how much.
//!
//! A visit adds 22 values to checksum 6, after the length of the last frame, a random number and the time:
//! f32 amount, u32 route, u32 player, nine f32 (what the crate type holds: 85 of one resource), f32 multiplier
//! (the amount is exactly 85 times this), nine f32 (what is paid). The nine are coin, wood, food, fame, skill, xp, shipments, export, influence.
//! A route pays the same amount all game long, for every resource and player, but the amount is not recorded.
//! It is found from visits that repeat: every such frame leaves the same rest.


use crate::types::{ReplayData, TradeIncome};
use crate::unit_checksum::{apply, back, linear, Frames, Map};
use std::collections::{HashMap, HashSet};

const VALUES: usize = 22;
/// What a crate of a trade route holds.
const CRATE: f32 = 85.0;
/// Resources a route can pay, XP first as every route starts with it.
const RESOURCES: [(usize, &str); 5] = [(5, "xp"), (2, "food"), (1, "wood"), (0, "coin"), (8, "influence")];
/// Multipliers that are tried: every float in between, so amounts from 2.7 to 170.
/// The small ones are of short routes and rare, so they are tried last.
const TIMES: [std::ops::Range<f32>; 2] = [0.25..2.0, 0.03125..0.25];
/// So many frames must leave the same rest. By chance, three do in less than one of 100 games.
const REPEATS: u32 = 3;
const MAX_FRAMES: usize = 12_000;

/// What a value adds at each place, moved back to before the first of the 22.
struct Places(Vec<Box<Map>>);

impl Places {
    fn new() -> Self {
        Places((0..VALUES).map(|p| linear(|v| (0..p).fold(v, |s, _| back(s)))).collect())
    }
    fn at(&self, place: usize, value: u32) -> u32 {
        apply(&self.0[place], value)
    }
    fn visit(&self, times: f32, route: u32, player: u32, resource: usize) -> u32 {
        let amount = (times * CRATE).to_bits();
        self.at(0, amount) ^ self.at(1, route) ^ self.at(2, player) ^ self.at(3 + resource, CRATE.to_bits()) ^ self.at(12, times.to_bits()) ^ self.at(13 + resource, amount)
    }
}

/// All visits by time. Their frames are taken out of the busy ones.
pub fn find(replay: &ReplayData, frames: &mut Frames) -> Vec<TradeIncome> {
    let routes = replay.starting_state.trade_routes.len().max(1) as u32;
    let slots: Vec<u32> = replay.players.iter().map(|p| p.slot_id).filter(|&s| s > 0).collect();
    if !replay.actions.iter().any(|a| a.details.contains_key("trade_route")) {
        return Vec::new();
    }
    let places = Places::new();
    let undo = linear(|v| (0..VALUES).fold(v, |s, _| back(s)));

    // The rests of all frames, for each random number they can have.
    let mut rests: Vec<(u32, u32)> = Vec::new();
    for &i in frames.busy.iter().take(MAX_FRAMES) {
        let end = apply(&undo, frames.list[i].1);
        rests.extend(frames.starts(i).into_iter().map(|s| (s ^ end, i as u32)));
    }
    rests.sort_unstable();
    rests.dedup();
    let mut repeated: Vec<(u32, u32, u32)> = Vec::new();
    for same in rests.chunk_by(|a, b| a.0 == b.0).filter(|s| s.len() >= REPEATS as usize) {
        repeated.push((same.len() as u32, same[0].0, frames.list[same[0].1 as usize].0));
    }
    repeated.sort_unstable_by(|a, b| b.cmp(a));

    // Who ordered a Trading Post at which route, and when first.
    let mut posts: HashMap<(u32, u32), u32> = HashMap::new();
    for a in &replay.actions {
        if let Some(route) = a.details.get("trade_route").and_then(|v| v.as_u64()) {
            posts.entry((route as u32, a.player_slot_id)).or_insert(a.time);
        }
    }
    let had_post = |route: u32, slot: u32, time: u32| posts.get(&(route, slot)).is_some_and(|&t| t < time);

    let mut known: Vec<(u32, f32)> = Vec::new();
    let explained = |known: &[(u32, f32)], rest: u32| {
        known.iter().any(|&(route, amount)| slots.iter().any(|&s| RESOURCES.iter().any(|r| places.visit(amount, route, s, r.0) == rest)))
    };
    // Every route pays XP until its owner chooses something else.
    let chose = |name: &str, slot: u32, time: u32| {
        replay.actions.iter().any(|a| a.command_id == 57 && a.player_slot_id == slot && a.time < time && a.details.get("resource_name").and_then(|v| v.as_str()) == Some(name))
    };
    for (range, (resource, name)) in TIMES.iter().flat_map(|t| RESOURCES.iter().map(move |r| (t, *r))) {
        let open: Vec<_> = repeated.iter().filter(|r| !explained(&known, r.1)).collect();
        if open.is_empty() || known.len() as u32 == routes {
            break;
        }
        let fixed = places.at(3 + resource, CRATE.to_bits());
        let mut wanted: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        let mut near = vec![0u64; 1 << 16];
        for &&(count, rest, time) in &open {
            for route in 0..routes {
                for &slot in slots.iter().filter(|&&s| had_post(route, s, time) && (name == "xp" || chose(name, s, time))) {
                    let w = rest ^ fixed ^ places.at(1, route) ^ places.at(2, slot);
                    near[(w >> 16) as usize] |= 1 << (w >> 10 & 63);
                    wanted.entry(w).or_default().push((route, count));
                }
            }
        }
        if wanted.is_empty() {
            continue;
        }
        let mut found: Vec<(u32, u32, f32)> = Vec::new();
        for bits in range.start.to_bits()..range.end.to_bits() {
            let times = f32::from_bits(bits);
            let amount = (times * CRATE).to_bits();
            let w = places.at(0, amount) ^ places.at(12, bits) ^ places.at(13 + resource, amount);
            if near[(w >> 16) as usize] >> (w >> 10 & 63) & 1 == 1 {
                found.extend(wanted.get(&w).into_iter().flatten().map(|&(route, count)| (count, route, times)));
            }
        }
        // The amount that explains most visits of a route.
        let mut total: HashMap<(u32, u32), u32> = HashMap::new();
        found.iter().for_each(|f| *total.entry((f.1, f.2.to_bits())).or_default() += f.0);
        for route in 0..routes {
            if known.iter().any(|k| k.0 == route) {
                continue;
            }
            let mut best: Vec<(u32, u32)> = total.iter().filter(|t| t.0 .0 == route).map(|t| (*t.1, t.0 .1)).collect();
            best.sort_unstable_by(|a, b| b.cmp(a));
            match best[..] {
                [(_, bits)] => known.push((route, f32::from_bits(bits))),
                [(most, bits), (next, _), ..] if most > next => known.push((route, f32::from_bits(bits))),
                _ => {}
            }
        }
    }

    let mut visits: HashMap<u32, (u32, u32, &str, f32)> = HashMap::new();
    for &(route, amount) in &known {
        for &slot in &slots {
            for (resource, name) in RESOURCES {
                visits.insert(places.visit(amount, route, slot, resource), (route, slot, name, amount * CRATE));
            }
        }
    }
    let mut used = HashSet::new();
    let mut out: Vec<TradeIncome> = rests
        .iter()
        .filter_map(|&(rest, i)| {
            let &(route, slot, resource, amount) = visits.get(&rest)?;
            // A checksum belongs to the update before the one its frame announces.
            let time_ms = frames.list[i as usize - 1].0;
            used.insert(i).then(|| TradeIncome { time_ms, player_slot_id: slot, route, resource: resource.into(), amount, had_post: had_post(route, slot, time_ms) })
        })
        .collect();
    out.sort_unstable_by_key(|v| v.time_ms);
    frames.busy.retain(|&i| !used.contains(&(i as u32)));
    log::debug!("trade income: {} repeated rests, {} not explained, amounts {known:?}, {} visits", repeated.len(), repeated.iter().filter(|r| !explained(&known, r.1)).count(), out.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checksum::add;

    #[test]
    fn a_visit_moved_back_is_the_checksum_of_its_values() {
        let (times, start) = (0.533_333_36_f32, 0x1234_5678);
        let mut values = vec![(times * CRATE).to_bits(), 1, 2];
        values.extend((0..9).map(|r| if r == 1 { CRATE.to_bits() } else { 0 }));
        values.push(times.to_bits());
        values.extend((0..9).map(|r| if r == 1 { (times * CRATE).to_bits() } else { 0 }));
        assert_eq!(values.len(), VALUES);
        let end = values.iter().fold(start, |s, &v| add(s, v));
        assert_eq!((0..VALUES).fold(end, |s, _| back(s)) ^ start, Places::new().visit(times, 1, 2, 1));
    }
}
