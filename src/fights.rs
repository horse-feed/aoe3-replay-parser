//! Finds fights and lost units in the orders of a replay.
//!
//! There is no command for a death, but there are two traces of it:
//! - The game takes a dead unit out of its control group, with a command of its own.
//! - An order lists only the selected units that still exist, so a dead unit is missing
//!   from the next order of its group.
//!
//! A unit with one of these traces that never appears again counts as lost. This is a
//! minimum: a unit that was in no control group and got no more orders is not noticed.
//! examples/fight_error.rs measures how often a unit called lost is alive: in 296 games
//! 0.1% with the first trace and 2.5% with the second, together 0.7%.

use crate::types::{GameAction, ReplayData};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Orders closer than this in time (ms) and place belong to the same fight.
const NEAR_TIME: u32 = 20_000;
const NEAR_PLACE: f64 = 35.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trace {
    LeftControlGroup,
    MissingFromOrder,
}

#[derive(Debug, Clone, Serialize)]
pub struct Loss {
    /// First moment at which the unit is known to be gone.
    pub time: u32,
    pub slot_id: u32,
    pub unit: u32,
    pub villager: bool,
    pub trace: Trace,
    /// Where the enemy last clicked it, or else where it was last sent.
    pub place: Option<(f64, f64)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Side {
    pub slot_id: u32,
    /// Orders to attack a unit or building of the other side.
    pub orders: usize,
    pub lost: usize,
    pub lost_villagers: usize,
}

/// Orders to attack the enemy close together, with at least one unit lost.
#[derive(Debug, Clone, Serialize)]
pub struct Fight {
    pub start: u32,
    pub end: u32,
    pub x: f64,
    pub z: f64,
    pub sides: Vec<Side>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Fights {
    pub fights: Vec<Fight>,
    pub losses: Vec<Loss>,
}

struct Click { time: u32, by: u32, x: f64, z: f64, target: u32 }

fn number(a: &GameAction, key: &str) -> Option<f64> {
    a.details.get(key).and_then(|v| v.as_f64())
}

/// `use_view`: also learn from what the recording player selected. Off only to measure the error.
pub fn find(r: &ReplayData, use_view: bool) -> Fights {
    let team: HashMap<u32, i32> = r.players.iter().map(|p| (p.slot_id, p.team_id)).collect();
    let start: HashMap<u32, (u32, &str)> = r.starting_state.objects.iter().map(|o| (o.id, (o.owner, o.name.as_str()))).collect();

    // Who owns what, and what is a building.
    let mut selected: HashMap<u32, HashMap<u32, u32>> = HashMap::new();
    let (mut buildings, mut deleted) = (HashSet::<u32>::new(), HashSet::<u32>::new());
    let mut last_seen: HashMap<u32, u32> = HashMap::new();
    for a in &r.actions {
        for &id in &a.selected_ids {
            *selected.entry(id).or_default().entry(a.player_slot_id).or_default() += 1;
            last_seen.insert(id, a.time);
        }
        let gather = a.details.contains_key("sets_gather_point");
        match a.command_id {
            1 | 2 | 4 | 46 => buildings.extend(&a.selected_ids),
            0 if gather => buildings.extend(&a.selected_ids),
            7 => deleted.extend(&a.selected_ids),
            _ => {}
        }
    }
    if use_view {
        for s in &r.recorder_view.selections {
            for &id in &s.ids {
                let t = last_seen.entry(id).or_default();
                *t = s.time.max(*t);
            }
        }
    }
    let mut owner: HashMap<u32, u32> = selected.iter()
        .filter_map(|(&id, by)| Some((id, *by.iter().max_by_key(|(slot, n)| (**n, **slot))?.0))).collect();
    for (&id, &(slot, _)) in &start {
        if slot > 0 { owner.insert(id, slot); } else { owner.remove(&id); }
    }
    let hostile = |a: &GameAction| -> Option<Click> {
        let target = number(a, "target_entity_id").filter(|_| a.command_id == 0)? as u32;
        let (x, z) = (number(a, "x")?, number(a, "z")?);
        let other = team.get(owner.get(&target)?)?;
        (x >= 0.0 && Some(other) != team.get(&a.player_slot_id)).then_some(Click { time: a.time, by: a.player_slot_id, x, z, target })
    };
    let clicks: Vec<Click> = r.actions.iter().filter_map(hostile).collect();
    let mut last_click: HashMap<u32, &Click> = HashMap::new();
    for c in &clicks { last_click.insert(c.target, c); }

    // Villagers: put up a building or were sent to gather, and never fought.
    let (mut built, mut gathered, mut fought) = (HashSet::<u32>::new(), HashSet::<u32>::new(), HashSet::<u32>::new());
    let resource = |id: u32| start.get(&id).is_some_and(|(slot, name)| {
        let n = name.to_ascii_lowercase();
        *slot == 0 && !n.contains("nugget") && (n.contains("tree") || n.contains("mine") || n.contains("berry"))
    });
    for a in &r.actions {
        let into = match a.command_id {
            3 if a.details.get("proto_name").and_then(|v| v.as_str()) != Some("TradingPost") => &mut built,
            53 => &mut fought,
            0 if a.details.contains_key("attack_move") || hostile(a).is_some() => &mut fought,
            0 if number(a, "target_entity_id").is_some_and(|t| resource(t as u32)) => &mut gathered,
            _ => continue,
        };
        into.extend(&a.selected_ids);
    }
    let villager = |id: u32| match start.get(&id) {
        Some((_, name)) => ["Settler", "Villager", "Coureur", "Miner"].iter().any(|v| name.contains(v)),
        None => !fought.contains(&id) && (built.contains(&id) || gathered.contains(&id)),
    };
    let counts = |id: u32| !buildings.contains(&id) && !deleted.contains(&id)
        && !start.get(&id).is_some_and(|(_, n)| n.contains("Crate") || n.contains("TownCenter") || n.contains("Flag"));

    // Every unit's last order: when, and with which others.
    let mut lost: HashMap<u32, Loss> = HashMap::new();
    let mut last_place: HashMap<u32, (f64, f64)> = HashMap::new();
    let mut last_order: HashMap<u32, (u32, Rc<HashSet<u32>>)> = HashMap::new();
    let place_of = |id: u32, since: u32, sent: Option<&(f64, f64)>| match last_click.get(&id) {
        Some(c) if c.time + NEAR_TIME > since => Some((c.x, c.z)),
        _ => sent.copied(),
    };
    // Regrouping removes units too, but adds units at the same moment.
    let groups: Vec<&GameAction> = r.actions.iter().filter(|a| a.command_id == 37).collect();
    let adds = |a: &GameAction| a.details.get("action_type").and_then(|v| v.as_u64()) == Some(1);
    let mut removed: HashMap<u32, u32> = HashMap::new();
    // Units still in a control group at the end are alive, whatever the other traces say.
    let mut grouped: HashMap<u32, HashSet<u64>> = HashMap::new();
    for a in &groups {
        let number = a.details.get("group").and_then(|v| v.as_u64()).unwrap_or(0);
        for &id in &a.selected_ids {
            let of = grouped.entry(id).or_default();
            if adds(a) { of.insert(number); } else { of.remove(&number); }
        }
    }
    let grouped = |id: &u32| grouped.get(id).is_some_and(|g| !g.is_empty());
    for (i, a) in groups.iter().enumerate() {
        if adds(a) || a.selected_ids.len() != 1 { continue; }
        let same = |b: &&&GameAction| b.time.abs_diff(a.time) <= 60;
        let regrouped = groups[..i].iter().rev().take_while(same).chain(groups[i..].iter().take_while(same))
            .any(|b| adds(b) && b.player_slot_id == a.player_slot_id);
        if !regrouped && last_seen[&a.selected_ids[0]] <= a.time + 600 { removed.insert(a.selected_ids[0], a.time); }
    }
    for a in &r.actions {
        if let Some(&time) = a.selected_ids.first().filter(|_| a.command_id == 37).and_then(|id| removed.get(id)).filter(|&&t| t == a.time) {
            let id = a.selected_ids[0];
            if counts(id) && !lost.contains_key(&id) {
                lost.insert(id, Loss { time, slot_id: a.player_slot_id, unit: id, villager: villager(id), trace: Trace::LeftControlGroup, place: place_of(id, time, last_place.get(&id)) });
            }
        }
        if !matches!(a.command_id, 0 | 9 | 12 | 18 | 53) || a.details.contains_key("sets_gather_point") || a.selected_ids.is_empty() { continue; }
        let now: Rc<HashSet<u32>> = Rc::new(a.selected_ids.iter().copied().collect());
        let mut before: Vec<(u32, Rc<HashSet<u32>>)> = Vec::new();
        for id in now.iter() {
            if let Some(o) = last_order.get(id) {
                if !before.iter().any(|b| Rc::ptr_eq(&b.1, &o.1)) { before.push(o.clone()); }
            }
        }
        for (then, group) in before {
            let kept = group.intersection(&now).count();
            let missing: Vec<u32> = group.difference(&now).copied()
                .filter(|id| last_order.get(id).is_some_and(|o| Rc::ptr_eq(&o.1, &group))).collect();
            if kept < 2 || missing.len() > kept { continue; }
            for id in missing {
                let later_click = last_click.get(&id).is_some_and(|c| c.time > a.time + 3000);
                if last_seen[&id] > a.time || later_click || !counts(id) || lost.contains_key(&id) || removed.contains_key(&id) || grouped(&id) { continue; }
                let Some(&slot) = owner.get(&id) else { continue };
                lost.insert(id, Loss { time: a.time, slot_id: slot, unit: id, villager: villager(id), trace: Trace::MissingFromOrder, place: place_of(id, then, last_place.get(&id)) });
            }
        }
        let to = number(a, "x").zip(number(a, "z")).filter(|p| p.0 >= 0.0);
        for &id in now.iter() {
            last_order.insert(id, (a.time, now.clone()));
            if let Some(to) = to { last_place.insert(id, to); }
        }
    }
    let mut losses: Vec<Loss> = lost.into_values().collect();
    losses.sort_by_key(|l| (l.time, l.unit));
    Fights { fights: group(&clicks, &losses), losses }
}

/// Joins attack orders that are close in time and place, and adds the losses there.
fn group(clicks: &[Click], losses: &[Loss]) -> Vec<Fight> {
    let near = |x: f64, z: f64, c: &Click| (x - c.x).hypot(z - c.z) <= NEAR_PLACE;
    let mut of: Vec<usize> = (0..clicks.len()).collect(); // the first click of each click's group
    fn root(of: &[usize], mut i: usize) -> usize {
        while of[i] != i { i = of[i]; }
        i
    }
    for i in 0..clicks.len() {
        for j in (0..i).rev().take_while(|&j| clicks[j].time + NEAR_TIME >= clicks[i].time) {
            if near(clicks[i].x, clicks[i].z, &clicks[j]) {
                let (a, b) = (root(&of, i), root(&of, j));
                of[a.max(b)] = a.min(b);
            }
        }
    }
    let mut groups: HashMap<usize, Vec<&Click>> = HashMap::new();
    for (i, c) in clicks.iter().enumerate() { groups.entry(root(&of, i)).or_default().push(c); }
    let mut groups: Vec<Vec<&Click>> = groups.into_values().filter(|g| g.len() >= 2).collect();
    groups.sort_by_key(|g| (g[0].time, g[0].target));
    let mut lost: Vec<Vec<&Loss>> = vec![Vec::new(); groups.len()];
    for l in losses {
        let Some((x, z)) = l.place else { continue };
        let at = groups.iter().position(|g| g[0].time <= l.time + 10_000 && l.time <= g[g.len() - 1].time + 20_000 && g.iter().any(|c| near(x, z, c)));
        if let Some(i) = at { lost[i].push(l); }
    }
    groups.iter().zip(&lost).filter(|(_, l)| !l.is_empty()).map(|(g, l)| {
        let middle = |mut v: Vec<f64>| { v.sort_by(f64::total_cmp); v[v.len() / 2] };
        let mut slots: Vec<u32> = g.iter().map(|c| c.by).chain(l.iter().map(|l| l.slot_id)).collect();
        slots.sort_unstable();
        slots.dedup();
        Fight {
            start: g[0].time, end: g[g.len() - 1].time,
            x: middle(g.iter().map(|c| c.x).collect()), z: middle(g.iter().map(|c| c.z).collect()),
            sides: slots.into_iter().map(|slot_id| Side {
                slot_id,
                orders: g.iter().filter(|c| c.by == slot_id).count(),
                lost: l.iter().filter(|l| l.slot_id == slot_id).count(),
                lost_villagers: l.iter().filter(|l| l.slot_id == slot_id && l.villager).count(),
            }).collect(),
        }
    }).collect()
}
