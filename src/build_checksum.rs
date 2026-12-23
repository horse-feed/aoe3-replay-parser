//! Finds out from the desync checksums what became of every order to place a building.
//!
//! The game adds a record to checksum 6 when it carries out an order: the type of the building, how many the player
//! may have and already has, whether the place is free and whether it was paid. A building that was placed adds
//! its type and place too. All of this is known or a small number, so the checksum of the frame can be computed for each way
//! the order can end, and compared. The record comes before the random number of the frame (spec, section 4.6).
//!
//! A frame in which something else was made as well, such as a shot, cannot be computed: its orders stay open.
//! All limits count work, not time, so every computer gets the same result.

use crate::checksum::{add, LABEL};
use crate::types::{GameAction, ReplayData};
use crate::unit_checksum::{back, length, Frames};
use std::collections::{HashMap, HashSet};

/// More ways than this, times the random numbers a frame can have, are not tried for one frame. By chance, one of 1000 such frames matches.
const MAX_WAYS: usize = 1 << 21;
/// Orders in one frame that did not end as the others.
const MAX_ODD: usize = 2;
const MAX_ORDERS: usize = 60;
/// Limits that are tried when that of the game's files is wrong: cards and ages change them.
const MAX_LIMIT: u32 = 30;
/// A Trading Post on a trade route adds its place along the route: a multiple of 0.05, up to this many.
const MAX_STEPS_OF_ROUTE: usize = 1200;
/// Up to so many ids are tried for buildings placed in the same frame, and this many buildings.
const MAX_IDS: usize = 400;
const MAX_TOGETHER: usize = 6;
/// Sums that `Open` keeps for a frame.
const MAX_OPEN: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    Placed,
    /// Placed without a cost, as by a wagon.
    PlacedFree,
    NotPaid,
    /// Something was in the way.
    Blocked,
    LimitReached,
    /// No free socket there.
    NoSocket,
    /// The game did nothing at all, as when the builder was dead by then.
    NotCarriedOut,
}

impl Outcome {
    pub fn placed(self) -> bool {
        matches!(self, Outcome::Placed | Outcome::PlacedFree)
    }

    pub fn name(self) -> &'static str {
        match self {
            Outcome::Placed | Outcome::PlacedFree => "placed",
            Outcome::NotPaid => "not_paid",
            Outcome::Blocked => "blocked",
            Outcome::LimitReached => "limit_reached",
            Outcome::NoSocket => "no_socket",
            Outcome::NotCarriedOut => "not_carried_out",
        }
    }
}

/// What a verdict follows from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proof {
    /// Checksum 6 of the frame.
    Checksum,
    /// The number of buildings at the next order of the same kind.
    Count,
    /// Checksum 16 of the frame has an object that the player gave orders later.
    Id,
    /// A unit that was made there in the same frame.
    Unit,
}

impl Proof {
    pub fn name(self) -> &'static str {
        match self {
            Proof::Checksum => "checksum",
            Proof::Count => "count",
            Proof::Id => "id",
            Proof::Unit => "unit",
        }
    }
}

/// What became of an order.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    /// Position of the order among the actions.
    pub action: usize,
    pub outcome: Outcome,
    /// How many of these buildings the player had before, and may have; of those with a limit.
    pub had: Option<(u32, u32)>,
    pub building_id: Option<u32>,
    /// Whether the id is just that of the only building it can be, and not in checksum 16.
    pub only_one: bool,
    pub proof: Proof,
}

#[derive(Debug, Default)]
pub struct Found {
    pub verdicts: Vec<Verdict>,
    /// Frames of orders that are not explained, with what checksum 6 may hold before the random number.
    pub open: HashMap<usize, Vec<u32>>,
    /// Frames that are explained: nothing else was made there.
    pub closed: HashSet<usize>,
}

struct Order {
    action: usize,
    slot: u32,
    unit: u32,
    limit: Option<u32>,
    /// Command 79, which has no place of its own.
    by_socket: bool,
    on_socket: bool,
    on_route: bool,
    /// x, height and z.
    place: [u32; 3],
    /// Points to the side of the building.
    side: [u32; 3],
}

impl Order {
    fn read(replay: &ReplayData, action: usize, a: &GameAction) -> Option<Self> {
        if a.command_id == 79 {
            return Some(Order { action, slot: a.player_slot_id, unit: 0, limit: None, by_socket: true, on_socket: true, on_route: false, place: [0; 3], side: [0; 3] });
        }
        let (Some([x, z]), Some([y, fx, fy, fz])) = (a.place, a.height_and_facing) else { return None };
        let unit = a.details.get("proto_id")?.as_u64()? as u32;
        // Old replays do not have the game's files: then the limit is found by trying.
        let data = replay.files.units.get(unit as usize);
        let on_route = a.details.contains_key("trade_route");
        // The vector up crossed with the direction. It must have the same rounding and signs of 0.
        let (o, n) = (1.0f32, 0.0f32);
        let side = [o * fz - n * fy, n * fx - n * fz, n * fy - o * fx].map(f32::to_bits);
        Some(Order {
            action, slot: a.player_slot_id, unit, limit: data.and_then(|d| d.build_limit), by_socket: false,
            on_socket: data.is_some_and(|d| d.needs_socket) || a.details.contains_key("socket"), on_route, place: [x, y, z].map(f32::to_bits), side,
        })
    }

    /// Checksum after the order ended in this way; without the place along the route, which comes last.
    fn after(&self, sum: u32, outcome: Outcome, had: Option<(u32, u32)>) -> u32 {
        let put = |sum: u32, values: &[u32]| values.iter().fold(sum, |s, &v| add(s, v));
        if outcome == Outcome::NotCarriedOut {
            return sum;
        }
        let mut sum = sum;
        if !self.by_socket {
            sum = put(sum, &[self.unit, had.map_or(u32::MAX, |h| h.1)]);
            if let Some((count, _)) = had {
                sum = add(sum, count);
            }
            if outcome == Outcome::LimitReached {
                return sum;
            }
            sum = put(sum, &[self.unit, self.slot]);
            sum = put(sum, &self.side);
        }
        // Corners of the building, and that the player can see the place.
        sum = put(sum, &[4, 1]);
        match outcome {
            Outcome::NoSocket => return add(sum, 0),
            Outcome::Blocked => return put(sum, &[LABEL, 0, 0]),
            _ if self.on_socket => sum = add(sum, LABEL),
            _ => {}
        }
        sum = put(sum, &[1, 1]);
        match outcome {
            Outcome::NotPaid => return add(sum, 0),
            Outcome::Placed => sum = add(sum, 1),
            _ => {}
        }
        let [x, y, z] = self.place;
        put(sum, &[self.unit, x, y, z, 0])
    }

    fn outcomes(&self) -> &'static [Outcome] {
        use Outcome::*;
        if self.by_socket {
            // What a new Trading Post adds here is not known.
            &[NotPaid, NotCarriedOut]
        } else if self.on_socket {
            &[Placed, PlacedFree, NotPaid, NoSocket, Blocked, NotCarriedOut]
        } else {
            &[Placed, PlacedFree, NotPaid, Blocked, NotCarriedOut]
        }
    }
}

/// Buildings of a type that a player has, as far as orders showed it.
#[derive(Debug, Clone, Copy)]
struct Known {
    limit: u32,
    count: u32,
    /// Orders since then that are open.
    since: u32,
}

/// The numbers that `had` can be.
fn numbers(order: &Order, known: Option<Known>, any_limit: bool) -> Vec<Option<(u32, u32)>> {
    if order.by_socket {
        return vec![None];
    }
    if any_limit {
        let mut all: Vec<_> = (1..=MAX_LIMIT).flat_map(|l| (0..=l).map(move |n| Some((n, l)))).collect();
        all.extend(order.limit.map(|_| None));
        return all;
    }
    match (known, order.limit) {
        (Some(k), _) => (k.count.saturating_sub(3)..=(k.count + k.since + 1).min(k.limit)).map(|n| Some((n, k.limit))).collect(),
        (None, Some(l)) => (0..=l).map(|n| Some((n, l))).collect(),
        (None, None) => vec![None],
    }
}

type Way = Vec<(Outcome, Option<(u32, u32)>)>;

struct Search<'a> {
    orders: &'a [Order],
    first: Vec<Vec<Option<(u32, u32)>>>,
    /// What the checksum can be before the random number.
    ends: &'a [u32],
    is_end: HashSet<u32>,
    route: &'a HashMap<u32, u32>,
    ways: usize,
    hits: Vec<Way>,
    way: Way,
}

impl Search<'_> {
    /// Tries all ways the orders from `k` on can end if just `odd` of them do not end as usual.
    fn run(&mut self, k: usize, sum: u32, odd: usize) {
        let orders = self.orders;
        let Some(order) = orders.get(k) else {
            self.ways += 1;
            if odd == 0 && self.is_end.contains(&sum) {
                self.hits.push(self.way.clone());
            }
            return;
        };
        if self.ways * self.ends.len() > MAX_WAYS || odd > orders.len() - k {
            return;
        }
        // The number follows from the last order of the same kind in this frame.
        let before = (0..k).rev().find(|&j| !orders[j].by_socket && (orders[j].slot, orders[j].unit) == (order.slot, order.unit) && self.way[j].0 != Outcome::NotCarriedOut);
        let follows = before.map(|j| self.way[j].1.map(|(n, l)| (n + self.way[j].0.placed() as u32, l)));
        let list = match follows { Some(had) => vec![had], None => self.first[k].clone() };
        for had in list {
            let full = had.is_some_and(|(n, l)| n >= l);
            let outcomes = if full { &[Outcome::LimitReached, Outcome::NotCarriedOut][..] } else { order.outcomes() };
            for (n, &outcome) in outcomes.iter().enumerate() {
                let is_odd = (n > 0 || order.by_socket || full) as usize;
                if is_odd > odd || (outcome == Outcome::NotCarriedOut && had != self.first[k].first().copied().unwrap_or(None) && follows.is_none()) {
                    continue;
                }
                self.way.push((outcome, had));
                let after = order.after(sum, outcome, had);
                if order.on_route && outcome.placed() {
                    if k + 1 == orders.len() {
                        self.ways += MAX_STEPS_OF_ROUTE;
                        if odd == is_odd && self.ends.iter().any(|&e| self.route.contains_key(&(back(e) ^ after))) {
                            self.hits.push(self.way.clone());
                        }
                    } else {
                        for &step in self.route.keys() {
                            self.run(k + 1, add(after, step), odd - is_odd);
                        }
                    }
                } else {
                    self.run(k + 1, after, odd - is_odd);
                }
                self.way.pop();
            }
        }
    }
}

/// What became of the orders to place a building.
///
/// `scramble` changes the checksums, to count how many verdicts come about by chance; it is 0 else.
pub fn find(replay: &ReplayData, frames: &Frames, scramble: u32) -> Found {
    let mut found = Found::default();
    let mut by_frame: Vec<(usize, Vec<Order>)> = Vec::new();
    for (n, a) in replay.actions.iter().enumerate().filter(|(_, a)| matches!(a.command_id, 3 | 79)) {
        // Orders are carried out in the next frame.
        let i = frames.list.partition_point(|f| f.0 <= a.time);
        let Some(order) = Order::read(replay, n, a).filter(|_| i > 2 && i < frames.list.len()) else { continue };
        match by_frame.last_mut() {
            Some(last) if last.0 == i => last.1.push(order),
            _ => by_frame.push((i, vec![order])),
        }
    }
    let mut route: HashMap<u32, u32> = HashMap::new();
    let mut step = 0.0f32;
    for n in 0..MAX_STEPS_OF_ROUTE as u32 {
        route.insert(step.to_bits(), n);
        step += 0.05;
    }
    let mut known: HashMap<(u32, u32), Known> = HashMap::new();
    let none = HashMap::new();
    for (i, orders) in &by_frame {
        let i = *i;
        let start = add(0, length(frames.list, i));
        let placed_ids = |ids: usize| (ids == 1).then(|| frames.single_object(i)).flatten();
        let ends = frames.ends(i, scramble);
        let first = |any: bool| -> Vec<_> { orders.iter().map(|o| numbers(o, known.get(&(o.slot, o.unit)).copied(), any)).collect() };
        // Only the place along the route of the last order can be computed; those before must be tried, which is too much for many.
        let routes = orders[..orders.len() - 1].iter().filter(|o| o.on_route).count();
        let mut search = Search { orders, first: first(false), ends: &ends, is_end: ends.iter().copied().collect(), route: if routes < 2 { &route } else { &none }, ways: 0, hits: Vec::new(), way: Vec::new() };
        let quiet = scramble == 0 && frames.is_quiet(i);
        if quiet {
            search.hits.push(orders.iter().map(|_| (Outcome::NotCarriedOut, None)).collect());
        } else if !ends.is_empty() && orders.len() <= MAX_ORDERS {
            for odd in 0..=MAX_ODD {
                if search.hits.is_empty() {
                    search.run(0, start, odd);
                }
            }
            for odd in 0..=1 {
                // With any place along a route as well, too many would fit by chance.
                if search.hits.is_empty() && orders.len() == 1 && !orders[0].on_route {
                    search.first = first(true);
                    search.ways = 0;
                    search.run(0, start, odd);
                }
            }
        }
        search.hits.sort_by_key(|h| format!("{h:?}"));
        search.hits.dedup();
        if let [way] = &search.hits[..] {
            found.closed.insert(i);
            let ids = placed_ids(way.iter().filter(|w| w.0.placed()).count());
            for (order, &(outcome, had)) in orders.iter().zip(way) {
                if let Some((n, limit)) = had.filter(|_| outcome != Outcome::NotCarriedOut) {
                    known.insert((order.slot, order.unit), Known { limit, count: n + outcome.placed() as u32, since: 0 });
                }
                let had = had.filter(|_| outcome != Outcome::NotCarriedOut);
                found.verdicts.push(Verdict { action: order.action, outcome, had, building_id: ids.filter(|_| outcome.placed()), proof: Proof::Checksum, only_one: false });
            }
            continue;
        }
        // What the frame probably starts with, for units that were made in the same frame.
        let mut sums = vec![start];
        for (k, order) in orders.iter().enumerate() {
            let usual = &search.first[k];
            let list = if orders.len() == 1 && search.first[k].len() < MAX_OPEN { usual.clone() } else { Vec::new() };
            let last = known.get(&(order.slot, order.unit)).map(|n| Some((n.count, n.limit))).or(order.limit.is_none().then_some(None));
            let list = if list.is_empty() || known.contains_key(&(order.slot, order.unit)) { last.into_iter().collect() } else { list };
            sums = if order.on_route || order.by_socket { Vec::new() } else {
                sums.iter().flat_map(|&s| list.iter().map(move |&had| order.after(s, Outcome::Placed, had))).take(MAX_OPEN).collect()
            };
            if let Some(k) = known.get_mut(&(order.slot, order.unit)) {
                k.since += 1;
            }
        }
        found.open.insert(i, sums);
    }
    by_count(&mut found, &by_frame);
    name_buildings(replay, frames, &mut found, &by_frame);
    found.verdicts.sort_by_key(|v| v.action);
    found
}

/// Open orders between two of the same kind that are known: if the number of buildings grew by as many, all were placed.
fn by_count(found: &mut Found, by_frame: &[(usize, Vec<Order>)]) {
    let verdicts: HashMap<usize, Verdict> = found.verdicts.iter().map(|v| (v.action, v.clone())).collect();
    // (Buildings after the last known order, their limit, open orders since).
    let mut last: HashMap<(u32, u32), (u32, u32, Vec<usize>)> = HashMap::new();
    for order in by_frame.iter().flat_map(|f| &f.1).filter(|o| !o.by_socket) {
        let key = (order.slot, order.unit);
        match verdicts.get(&order.action) {
            Some(v) => {
                let Some((n, limit)) = v.had else { continue };
                if let Some((before, _, open)) = last.insert(key, (n + v.outcome.placed() as u32, limit, Vec::new())) {
                    if !open.is_empty() && n == before + open.len() as u32 {
                        for (k, action) in open.into_iter().enumerate() {
                            found.verdicts.push(Verdict { action, outcome: Outcome::Placed, had: Some((before + k as u32, limit)), building_id: None, proof: Proof::Count, only_one: false });
                        }
                    }
                }
            }
            None => if let Some(l) = last.get_mut(&key) { l.2.push(order.action) },
        }
    }
}

/// The ids of buildings that were placed in the same frame as others, or as something else happened to another object,
/// from the ids that their player selected later.
fn name_buildings(replay: &ReplayData, frames: &Frames, found: &mut Found, by_frame: &[(usize, Vec<Order>)]) {
    let units = &replay.files.units;
    let mut taken: HashSet<u32> = replay.starting_state.objects.iter().map(|o| o.id).collect();
    let mut objects = taken.clone();
    taken.extend(found.verdicts.iter().filter_map(|v| v.building_id));
    // First use of each object, and the units ordered there.
    let mut first: HashMap<(u32, u32), (u32, HashSet<&str>)> = HashMap::new();
    // Buildings neither build nor take a stance.
    taken.extend(replay.actions.iter().filter(|a| matches!(a.command_id, 3 | 53)).flat_map(|a| &a.selected_ids));
    for a in replay.actions.iter() {
        objects.extend(&a.selected_ids);
        if matches!(a.command_id, 0 | 3 | 53) {
            continue;
        }
        for &id in a.selected_ids.iter().filter(|id| !taken.contains(id)) {
            let used = first.entry((a.player_slot_id, id)).or_insert((a.time, HashSet::new()));
            if a.command_id == 2 && !a.details.contains_key("card_name") {
                used.1.extend(a.details.get("proto_name").and_then(|v| v.as_str()));
            }
        }
    }
    objects.extend((0..frames.list.len()).filter_map(|i| frames.single_object(i)));
    let mut first: Vec<(u32, u32, u32, HashSet<&str>)> = first.into_iter().map(|((slot, id), (t, made))| (t, slot, id, made)).collect();
    first.sort_unstable_by_key(|f| (f.0, f.2));
    let trains = |unit: u32, made: &HashSet<&str>| units.get(unit as usize).is_some_and(|u| made.iter().all(|m| u.trains.iter().any(|t| t == m)));
    let place: HashMap<usize, usize> = found.verdicts.iter().enumerate().map(|(k, v)| (v.action, k)).collect();
    for (i, orders) in by_frame {
        let is_open = orders.len() == 1 && !place.contains_key(&orders[0].action) && frames.list[*i].2 != 0;
        let placed: Vec<&Order> = orders.iter().filter(|o| is_open || place.get(&o.action).is_some_and(|&k| found.verdicts[k].outcome.placed() && found.verdicts[k].building_id.is_none())).collect();
        let (time, _, sum) = frames.list[*i];
        if placed.is_empty() || placed.len() > MAX_TOGETHER {
            continue;
        }
        let pools: Vec<Vec<u32>> = placed.iter().map(|o| {
            first.iter().filter(|f| f.0 > time && f.1 == o.slot && (o.by_socket || f.3.is_empty() || o.on_socket || trains(o.unit, &f.3))).map(|f| f.2).take(MAX_IDS).collect()
        }).collect();
        let ids = if let [pool] = &pools[..] {
            // Something happened to one other object before or after.
            let put = |id: u32| add(add(0, LABEL), id);
            let mut hits = pool.iter().filter(|&&id| {
                if put(id) == sum {
                    return true;
                }
                let other = [back(back(back(sum) ^ id) ^ LABEL) ^ add(0, LABEL), back(sum) ^ add(put(id), LABEL)];
                other.iter().any(|o| *o != id && objects.contains(o))
            });
            hits.next().filter(|_| hits.next().is_none()).map(|&id| vec![id])
        } else {
            ids_of(&pools, sum)
        };
        for (order, id) in placed.iter().zip(ids.into_iter().flatten()) {
            match place.get(&order.action) {
                Some(&k) => found.verdicts[k].building_id = Some(id),
                None => found.verdicts.push(Verdict { action: order.action, outcome: Outcome::Placed, had: None, building_id: Some(id), only_one: false, proof: Proof::Id }),
            }
            taken.insert(id);
        }
    }
    let open: Vec<(usize, u32)> = by_frame.iter().flat_map(|f| &f.1).filter(|o| !place.contains_key(&o.action) && !o.by_socket).map(|o| (o.action, o.unit)).collect();
    let named: HashSet<usize> = found.verdicts.iter().filter(|v| v.building_id.is_some()).map(|v| v.action).collect();
    // A building that makes units and only one without an id that can make them.
    for (time, slot, id, made) in first.iter().filter(|f| !f.3.is_empty() && !taken.contains(&f.2)) {
        if open.iter().any(|&(k, unit)| !named.contains(&k) && replay.actions[k].player_slot_id == *slot && replay.actions[k].time < *time && trains(unit, made)) {
            continue;
        }
        let mut able = found.verdicts.iter_mut().filter(|v| v.outcome.placed() && v.building_id.is_none()).filter(|v| {
            let a = &replay.actions[v.action];
            a.time < *time && a.player_slot_id == *slot && a.details.get("proto_id").and_then(|p| p.as_u64()).is_some_and(|p| trains(p as u32, made))
        });
        if let (Some(v), None) = (able.next(), able.next()) {
            (v.building_id, v.only_one) = (Some(*id), true);
        }
    }
}

/// One id of each list, so that these objects, made one after the other, give checksum 16.
fn ids_of(pools: &[Vec<u32>], sum: u32) -> Option<Vec<u32>> {
    let put = |s: u32, id: u32| add(add(s, LABEL), id);
    if let [a, b] = pools {
        let half: HashMap<u32, u32> = a.iter().map(|&id| (put(0, id), id)).collect();
        let mut hits = b.iter().filter_map(|&id| half.get(&(back(back(sum) ^ id) ^ LABEL)).filter(|&&a| a != id).map(|&a| vec![a, id]));
        let hit = hits.next()?;
        return hits.next().is_none().then_some(hit);
    }
    // The ids of objects made one after the other mostly count up; of more than two, only those are found.
    let mut hits = pools[0].iter().filter_map(|&id| {
        let ids: Vec<u32> = (0..pools.len() as u32).map(|k| id + k).collect();
        (ids.iter().fold(0, |s, &id| put(s, id)) == sum).then_some(ids)
    });
    let hit = hits.next()?;
    hits.next().is_none().then_some(hit)
}

/// Units that were made in a frame with an open order: they fit only if the building was placed.
pub(crate) fn placed_beside(replay: &ReplayData, open: &HashMap<usize, Vec<u32>>, made: &HashSet<u32>) -> Vec<Verdict> {
    let next: HashSet<u32> = open.iter().filter(|(_, sums)| !sums.is_empty()).filter_map(|(&i, _)| Some(replay.world_checksums.get(i)?.0)).filter(|t| made.contains(t)).collect();
    let frame = |time: u32| replay.world_checksums.get(replay.world_checksums.partition_point(|f| f.0 <= time)).map(|f| f.0);
    replay.actions.iter().enumerate().filter(|(_, a)| a.command_id == 3 && !a.details.contains_key("build_result") && frame(a.time).is_some_and(|t| next.contains(&t)))
        .map(|(action, _)| Verdict { action, outcome: Outcome::Placed, had: None, building_id: None, only_one: false, proof: Proof::Unit }).collect()
}

/// Writes the verdicts into the orders: `placed`, `build_result`, `building_id`, `had` and `build_limit`.
pub(crate) fn mark(actions: &mut [GameAction], verdicts: &[Verdict]) {
    for v in verdicts {
        let Some(a) = actions.get_mut(v.action) else { continue };
        let d = &mut a.details;
        d.insert("placed".into(), v.outcome.placed().into());
        d.insert("build_result".into(), v.outcome.name().into());
        d.insert("build_proof".into(), v.proof.name().into());
        if v.outcome == Outcome::PlacedFree {
            d.insert("free".into(), true.into());
        }
        if let Some((n, limit)) = v.had {
            d.insert("had".into(), n.into());
            d.insert("build_limit".into(), limit.into());
        }
        if let Some(id) = v.building_id {
            d.insert("building_id".into(), id.into());
            if v.only_one {
                d.insert("building_id_proof".into(), "only_one".into());
            }
        }
    }
}

/// Verdicts of a changed game or changed checksums, to measure how many come about by chance.
pub fn verdicts(replay: &ReplayData, scramble: u32) -> Vec<Verdict> {
    Frames::new(&replay.world_checksums, &replay.shots).map_or(Vec::new(), |f| find(replay, &f, scramble).verdicts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checksum::object_event;
    use crate::game_files::UnitData;

    const HOUSE: [f32; 3] = [40.0, -1.0, 154.0];

    /// Frames of 50 ms in which the random numbers count on; `records` are the values that orders add to a frame.
    fn game(orders: &[(u32, u32)], records: &[(usize, Vec<u32>, u32)]) -> ReplayData {
        let mut r = ReplayData::default();
        let unit = |name: &str, build_limit| UnitData { name: name.into(), build_limit, trains: vec!["Settler".into()], ..Default::default() };
        r.files.units = vec![unit("House", Some(20)), unit("Barracks", None)];
        let mut state = 12_345u32;
        r.world_checksums = (0..400).map(|i: usize| {
            state = state.wrapping_mul(214_013).wrapping_add(2_531_011) & 0x7FFF_FFFF;
            let time = |i: usize| i as u32 * 50;
            let last = time(i.saturating_sub(1));
            let start = add(0, last - time(i.saturating_sub(2)));
            let record = records.iter().find(|r| r.0 == i);
            let sum = record.map_or(start, |r| r.1.iter().fold(start, |s, &v| add(s, v)));
            (time(i), add(add(sum, state >> 16), last + 100), record.map_or(0, |r| r.2))
        }).collect();
        r.shots = vec![false; 400];
        r.actions = orders.iter().map(|&(time, unit)| {
            let mut a = GameAction { time, command_id: 3, player_slot_id: 2, place: Some([HOUSE[0], HOUSE[2]]), height_and_facing: Some([HOUSE[1], 0.0, 0.0, -1.0]), ..Default::default() };
            a.details.insert("proto_id".into(), unit.into());
            a
        }).collect();
        r
    }

    /// The record up to the check of the place, as the game writes it.
    fn head(unit: u32, limit: &[u32]) -> Vec<u32> {
        [&[unit][..], limit, &[unit, 2, (-1.0f32).to_bits(), 0, 0, 4, 1]].concat()
    }

    fn object(unit: u32) -> Vec<u32> {
        [&[unit][..], &HOUSE.map(f32::to_bits), &[0]].concat()
    }

    fn list(r: &ReplayData) -> Vec<(usize, Outcome, Option<(u32, u32)>, Option<u32>)> {
        verdicts(r, 0).into_iter().map(|v| (v.action, v.outcome, v.had, v.building_id)).collect()
    }

    #[test]
    fn every_outcome_is_told_apart() {
        let records = [
            (101, [head(0, &[20, 3]), vec![1, 1, 1], object(0)].concat(), object_event(700)),
            (121, [head(0, &[20, 4]), vec![LABEL, 0, 0]].concat(), 0),
            (141, [head(0, &[20, 4]), vec![1, 1, 0]].concat(), 0),
            (161, [head(1, &[u32::MAX]), vec![1, 1], object(1)].concat(), object_event(701)),
            (201, vec![0, 20, 20], 0),
        ];
        let r = game(&[(5000, 0), (6000, 0), (7000, 0), (8000, 1), (9000, 1), (10_000, 0)], &records);
        use Outcome::*;
        assert_eq!(list(&r), [
            (0, Placed, Some((3, 20)), Some(700)), (1, Blocked, Some((4, 20)), None), (2, NotPaid, Some((4, 20)), None),
            (3, PlacedFree, None, Some(701)), (4, NotCarriedOut, None, None), (5, LimitReached, Some((20, 20)), None),
        ]);
        assert!(verdicts(&r, 77).is_empty());
    }

    #[test]
    fn a_limit_that_was_reached() {
        let r = game(&[(5000, 0)], &[(101, vec![0, 20, 20], 0)]);
        assert_eq!(list(&r), [(0, Outcome::LimitReached, Some((20, 20)), None)]);
    }

    #[test]
    fn two_in_one_frame_and_an_unknown_one_between() {
        let place = |n: u32| [head(0, &[20, n]), vec![1, 1, 1], object(0)].concat();
        // The second frame has something else in it as well.
        let records = [(101, [place(0), place(1)].concat(), 5), (121, [place(2), vec![99]].concat(), 5), (141, place(3), object_event(702))];
        let r = game(&[(5000, 0), (5000, 0), (6000, 0), (7000, 0)], &records);
        let v = verdicts(&r, 0);
        assert_eq!(v.iter().map(|v| (v.had, v.proof)).collect::<Vec<_>>(),
            [(Some((0, 20)), Proof::Checksum), (Some((1, 20)), Proof::Checksum), (Some((2, 20)), Proof::Count), (Some((3, 20)), Proof::Checksum)]);
    }

    #[test]
    fn odd_values_do_no_harm() {
        let mut r = game(&[(0, 0), (5000, 9), (u32::MAX, 0)], &[]);
        r.actions[1].place = None;
        r.world_checksums.truncate(300);
        verdicts(&r, 0);
    }
}
