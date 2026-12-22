//! Measures how often `fights` calls a living unit lost.
//!
//!     cargo run --release --example fight_error -- FILE...
//!
//! The rule runs without the recording player's selections. A unit called lost that this
//! player selects again later was alive. As a control, the same is counted for units that
//! were given an order at a similar time.

use aoe3_parser::{fights, parse_replay};
use std::collections::HashMap;

fn main() {
    // [lost, of these alive, villagers lost, of these alive, control, of these seen again]
    let mut sum = [0usize; 6];
    let mut by_trace = [[0usize; 2]; 2];
    let (mut games, mut fights_found, mut both, mut later) = (0, 0, 0, [0usize; 2]);
    for file in std::env::args().skip(1) {
        let Ok(r) = parse_replay(&file) else { continue };
        let me = r.viewpoint as u32;
        let mut last: HashMap<u32, u32> = HashMap::new();
        for s in &r.recorder_view.selections {
            for &id in &s.ids { last.insert(id, s.time); }
        }
        if last.is_empty() { continue; }
        games += 1;
        let end = (r.duration_seconds * 1000.0) as u32;
        let found = fights::find(&r, false);
        fights_found += found.fights.len();
        both += found.fights.iter().filter(|f| f.sides.iter().filter(|s| s.lost > 0).count() > 1).count();
        let lost: HashMap<u32, u32> = found.losses.iter().map(|l| (l.unit, l.time)).collect();
        for l in found.losses.iter().filter(|l| l.slot_id == me) {
            let alive = last.get(&l.unit).is_some_and(|&t| t > l.time + 2000);
            sum[0] += 1;
            sum[1] += alive as usize;
            by_trace[l.trace as usize][0] += 1;
            by_trace[l.trace as usize][1] += alive as usize;
            if l.villager { sum[2] += 1; sum[3] += alive as usize; }
            if l.time + 90_000 > end { later[0] += 1; later[1] += alive as usize; }
        }
        for a in r.actions.iter().filter(|a| a.player_slot_id == me && a.command_id == 0 && a.selected_ids.len() > 1 && a.time + 90_000 < end).step_by(10) {
            let id = a.selected_ids[a.time as usize % a.selected_ids.len()];
            if lost.get(&id).is_some_and(|&t| t < a.time + 60_000) { continue; }
            sum[4] += 1;
            sum[5] += last.get(&id).is_some_and(|&t| t > a.time + 2000) as usize;
        }
    }
    let part = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    println!("{games} games, {fights_found} fights, {both} with losses on both sides");
    println!("lost: {}, alive {:.2}%; villagers {}, alive {:.2}%; last 90 s {}, alive {:.2}%",
        sum[0], part(sum[1], sum[0]), sum[2], part(sum[3], sum[2]), later[0], part(later[1], later[0]));
    for (name, [n, alive]) in ["left control group", "missing from order"].iter().zip(by_trace) {
        println!("  {name}: {n}, alive {:.2}%", part(alive, n));
    }
    println!("control: {} ordered units, selected again {:.2}%", sum[4], part(sum[5], sum[4]));
}
