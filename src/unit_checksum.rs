//! Finds out from the desync checksums which units came out of which building, and when.
//!
//! Checksum 6 of a frame starts with three values that can be known: the length of the frame, a
//! random number and the game time. After them, every object made in that frame adds its unit type
//! and its place, and a unit is made exactly where its building stands (spec, section 4.6). So for
//! each building and each unit ordered there, the checksum of the frame can be computed and
//! compared. A match is as good as certain; no match means nothing, because a frame in which
//! something else was made as well, such as a projectile, cannot be computed.
//!
//! A CRC is linear, which keeps this fast: the place of m units is one value for each building and
//! unit, and moving a checksum past m units is one table lookup.
//!
//! All limits count work, not time, so every computer gets the same result.

use crate::checksum::{add, object_event, LABEL, TABLE};
use crate::game_files::UnitData;
use crate::types::{GameAction, Production, ReplayData};
use std::collections::{HashMap, HashSet};

/// How many units of one kind come out of a building at once.
const BATCHES: [usize; 6] = [1, 2, 3, 4, 5, 10];
const MAX_BATCH: usize = 10;
/// The most units of a shipment.
const MAX_UNITS: usize = 30;
/// Batches up to this size are looked for when two buildings finish in the same frame.
const MAX_TOGETHER: usize = 5;
/// An order counts for units that appear up to this much later.
const ORDER_LASTS_MS: u32 = 600_000;
/// A frame that can be explained in more ways than this is left out, for one group of units and for
/// two. In 136 games, this kept the matches to expect by chance at 0.4 of 9,000 and 0.9 of 150.
const MAX_WAYS: usize = 1 << 15;
const MAX_WAYS_FOR_TWO: usize = 1 << 17;
/// Orders in two buildings this close together were one click.
const ONE_CLICK_MS: u32 = 1500;
/// A height is searched this many floats around the expected one.
const FLOATS_AROUND: i64 = 3_000_000;
/// Steps in which the heights are searched.
const ROUNDS: usize = 8;
/// More buildings than this in one game are ignored.
const MAX_PLACES: usize = 400;

/// What each step may cost, in steps of its innermost loop (roughly 1 to 3 ns each).
const TRACKING_WORK: u64 = 120_000_000;
const HEIGHT_WORK: u64 = 100_000_000;
const BESIDE_WORK: u64 = 20_000_000;
const SHIPMENT_WORK: u64 = 50_000_000;
const TRAINED_WORK: u64 = 100_000_000;
const PAIR_WORK: u64 = 30_000_000;

/// Takes `cost` from what is left; false if there is not enough.
fn spend(left: &mut u64, cost: usize) -> bool {
    let rest = left.checked_sub(cost as u64);
    *left = rest.unwrap_or(0);
    rest.is_some()
}

/// Position of each table entry by its first byte, to undo a step.
const FIRST_BYTE: [u8; 256] = {
    let mut places = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        places[(TABLE[i] >> 24) as usize] = i as u8;
        i += 1;
    }
    places
};

/// Undoes `add(_, 0)`; `add(s, v)` is `add(s ^ v, 0)`.
fn back(sum: u32) -> u32 {
    (0..4).fold(sum, |s, _| {
        let i = FIRST_BYTE[(s >> 24) as usize];
        ((s ^ TABLE[i as usize]) << 8) | i as u32
    })
}

/// A linear map of 32 bits, as a table for each byte.
type Map = [[u32; 256]; 4];

fn apply(map: &Map, v: u32) -> u32 {
    map[0][(v & 255) as usize] ^ map[1][(v >> 8 & 255) as usize] ^ map[2][(v >> 16 & 255) as usize] ^ map[3][(v >> 24) as usize]
}

fn linear(f: impl Fn(u32) -> u32) -> Box<Map> {
    let bits: Vec<u32> = (0..32).map(|b| f(1 << b)).collect();
    let mut map = Box::new([[0u32; 256]; 4]);
    for (byte, table) in map.iter_mut().enumerate() {
        for (v, out) in table.iter_mut().enumerate() {
            *out = (0..8).filter(|b| v >> b & 1 == 1).fold(0, |s, b| s ^ bits[byte * 8 + b]);
        }
    }
    map
}

/// What one unit adds: its type, x, height, z and a 1.
fn add_unit(sum: u32, unit: u32, x: u32, height: u32, z: u32) -> u32 {
    add(add(add(add(add(sum, unit), x), height), z), 1)
}

struct Maps {
    /// Moves a checksum past m units, and back.
    past: Vec<Box<Map>>,
    before: Vec<Box<Map>>,
    /// From what the height adds to the checksum of m units back to the height.
    height: Vec<Option<Box<Map>>>,
}

impl Maps {
    fn new() -> Self {
        Maps {
            past: (0..=MAX_UNITS).map(|m| linear(|v| (0..5 * m).fold(v, |s, _| add(s, 0)))).collect(),
            before: (0..=MAX_BATCH).map(|m| linear(|v| (0..5 * m).fold(v, |s, _| back(s)))).collect(),
            height: (0..=MAX_BATCH).map(|m| inverse(|h| (0..m).fold(0, |s, _| add_unit(s, 0, 0, h, 0)) ^ (0..m).fold(0, |s, _| add_unit(s, 0, 0, 0, 0)))).collect(),
        }
    }
}

/// The inverse of a linear map, if there is one.
fn inverse(f: impl Fn(u32) -> u32) -> Option<Box<Map>> {
    let mut rows: Vec<(u32, u32)> = (0..32).map(|b| (f(1 << b), 1 << b)).collect();
    for b in 0..32 {
        let pivot = (b..32).find(|&i| rows[i].0 >> b & 1 == 1)?;
        rows.swap(b, pivot);
        let row = rows[b];
        for (i, other) in rows.iter_mut().enumerate() {
            if i != b && other.0 >> b & 1 == 1 {
                *other = (other.0 ^ row.0, other.1 ^ row.1);
            }
        }
    }
    Some(linear(|v| rows[v.trailing_zeros() as usize].1))
}

/// The game's random numbers: the state changes with every one drawn, and the upper half is the number.
fn draw(state: u32) -> u32 {
    state.wrapping_mul(214_013).wrapping_add(2_531_011) & 0x7FFF_FFFF
}

/// Frames in which something was made, with the values that checksum 6 can start with.
struct Frames<'a> {
    /// Time, checksum 6 and checksum 16.
    list: &'a [(u32, u32, u32)],
    /// How much later the game's clock is than the time in the list.
    clock: u32,
    /// State of the random numbers in frames where nothing was made.
    states: Vec<Option<u32>>,
    busy: Vec<usize>,
}

impl<'a> Frames<'a> {
    fn new(list: &'a [(u32, u32, u32)]) -> Option<Self> {
        if list.len() < 200 {
            return None;
        }
        // A frame in which nothing was made holds only the three values, so its random number follows from them.
        let random = |i: usize, clock: u32| {
            let (last, now) = (list[i - 1].0, list[i].0);
            Some(back(back(list[i].1) ^ last.wrapping_add(clock)) ^ add(0, now.wrapping_sub(last))).filter(|&v| v < 0x8000)
        };
        // 35 ms in single player, 100 ms in multiplayer: the length of the first frame.
        let clock = [100, 35].into_iter().max_by_key(|&c| (1..list.len().min(2000)).filter(|&i| random(i, c).is_some()).count())?;
        let numbers: Vec<Option<u32>> = (0..list.len()).map(|i| if i == 0 { None } else { random(i, clock) }).collect();
        let states = track(&numbers);
        let busy = (3..list.len()).filter(|&i| numbers[i].is_none() && list[i].0 != list[i - 1].0).collect();
        Some(Frames { list, clock, states, busy })
    }

    /// Checksum 6 after its first three values, for every random number that the frame can have.
    fn starts(&self, i: usize) -> Vec<u32> {
        let Some(mut state) = self.states[i.saturating_sub(40)..i].iter().rev().find_map(|s| *s) else { return Vec::new() };
        let end = self.states[i + 1..].iter().take(40).find_map(|s| *s);
        let mut numbers: Vec<u32> = Vec::new();
        for n in 0..1500 {
            state = draw(state);
            if Some(state) == end {
                break;
            }
            // Without the state after the frame, only the likely ones.
            if n < 300 || end.is_some() {
                numbers.push(state >> 16);
            }
            if n == 1499 {
                numbers.truncate(300);
            }
        }
        numbers.sort_unstable();
        numbers.dedup();
        let (last, now) = (self.list[i - 1].0, self.list[i].0);
        numbers.into_iter().map(|r| add(add(add(0, now.wrapping_sub(last)), r), last.wrapping_add(self.clock))).collect()
    }

    /// The object of a frame with a single object event.
    fn single_object(&self, i: usize) -> Option<u32> {
        let id = back(self.list.get(i)?.2) ^ add(0, LABEL);
        (id & 0x3FFFF < 8000 && id >> 18 < 500 && object_event(id) == self.list[i].2).then_some(id)
    }
}

/// Follows the state of the random numbers through the game, from the numbers of the frames that show one.
fn track(numbers: &[Option<u32>]) -> Vec<Option<u32>> {
    const RUN: usize = 6;
    let shown: Vec<(usize, u32)> = numbers.iter().enumerate().skip(20).filter_map(|(i, n)| n.map(|n| (i, n))).collect();
    let mut states = vec![None; numbers.len()];
    let mut left = TRACKING_WORK;
    let mut at = 0;
    'start: while at + RUN <= shown.len() {
        // Frames in a row draw few random numbers between them.
        if shown[at + RUN - 1].0 - shown[at].0 >= RUN {
            at += 1;
            continue;
        }
        // The lower half of the state is unknown, but only one fits the next numbers.
        let first = shown[at].1 << 16;
        let mut fits: Vec<(u32, u32)> = (0..0x10000).map(|low| (first | low, first | low)).collect();
        for &(_, number) in &shown[at + 1..at + RUN] {
            fits.retain_mut(|(_, state)| {
                for n in 1..=200 {
                    *state = draw(*state);
                    if *state >> 16 == number {
                        return spend(&mut left, n);
                    }
                }
                spend(&mut left, 200);
                false
            });
        }
        if left == 0 {
            break;
        }
        let [(state, _)] = fits[..] else { at += RUN; continue };
        let mut state = state;
        states[shown[at].0] = Some(state);
        for next in at + 1..shown.len() {
            let mut n = 0;
            loop {
                state = draw(state);
                n += 1;
                if state >> 16 == shown[next].1 {
                    break;
                }
                if n == 1500 || !spend(&mut left, 1) {
                    // Lost, as after a frame with very many random numbers: start again here.
                    at = next;
                    continue 'start;
                }
            }
            states[shown[next].0] = Some(state);
        }
        break;
    }
    states
}

/// A building that makes units.
struct Place {
    slot: u32,
    /// Id of the building's own type.
    unit: usize,
    id: Option<u32>,
    since: u32,
    x: f32,
    z: f32,
    /// The bits of the height. The start of the recording has it, else it must be found.
    height: Option<u32>,
    /// About how high it stands, from the ground below it.
    expected: f32,
    margin: f32,
    /// On level ground the height is exactly that of the ground.
    level: bool,
    water: bool,
    /// How many heights were computed for it, to know how many fit by chance.
    trials: f64,
}

/// Floats in order, as whole numbers.
fn ordinal(f: f32) -> i64 {
    let bits = f.to_bits();
    if bits >> 31 == 1 { -((bits & 0x7FFF_FFFF) as i64) } else { bits as i64 }
}

impl Place {
    fn may_stand_at(&self, height: u32) -> bool {
        let h = f32::from_bits(height);
        if self.water {
            return h.abs() <= 8.0 && h * 2.0 == (h * 2.0).round();
        }
        if self.level {
            return h == self.expected;
        }
        (h - self.expected).abs() <= self.margin && (ordinal(h) - ordinal(self.expected)).abs() < FLOATS_AROUND
    }

    /// Whether a height that fits so many frames, in so many ways, cannot be chance.
    fn is_certain(&self, height: u32, frames: usize, patterns: usize) -> bool {
        const ALL: f64 = 4_294_967_296.0;
        let off = (f32::from_bits(height) - self.expected).abs();
        // Heights at least as close to the expected one.
        let as_close = if self.water { 33.0 } else { (ordinal(self.expected + off) - ordinal(self.expected - off)) as f64 + 1.0 };
        let chance = (self.trials / ALL).powi(frames as i32) * as_close;
        // Units made elsewhere again and again also give the same wrong height each time, if a plausible one by rare chance.
        let share = as_close / ALL;
        frames >= 2 && chance < 0.001 && (share < 0.0002 || (frames >= 4 && patterns >= 2 && share < 0.0014))
    }
}

/// A unit ordered in a building.
struct Candidate {
    place: usize,
    unit: u32,
    /// Times of the orders, sorted.
    orders: Vec<u32>,
    /// Shortest time from an order to the unit.
    soonest: u32,
}

impl Candidate {
    fn active(&self, time: u32, lasts: u32) -> bool {
        let before = self.orders.partition_point(|o| o.saturating_add(self.soonest) <= time);
        before > 0 && time < self.orders[before - 1].saturating_add(lasts)
    }

    /// Orders of the same unit in both buildings at the same moment.
    fn shared_orders(&self, other: &Candidate) -> usize {
        self.orders.iter().filter(|&&o| {
            let i = other.orders.partition_point(|&t| t.saturating_add(ONE_CLICK_MS) <= o);
            other.orders.get(i).map_or(false, |&t| t < o.saturating_add(ONE_CLICK_MS))
        }).count()
    }

    /// What 0 to `most` of these units add to the checksum.
    fn sums(&self, place: &Place, height: u32, most: usize) -> Vec<u32> {
        let mut sums = vec![0];
        for m in 0..most {
            sums.push(add_unit(sums[m], self.unit, place.x.to_bits(), height, place.z.to_bits()));
        }
        sums
    }
}

fn number(a: &GameAction, key: &str) -> Option<f64> {
    a.details.get(key).and_then(|v| v.as_f64())
}

/// Every building that can make units, from the start of the recording and from the orders.
fn places(replay: &ReplayData, frames: &Frames) -> Vec<Place> {
    let units = &replay.files.units;
    let trains = |u: usize| units.get(u).map_or(false, |u: &UnitData| !u.trains.is_empty() && !u.moves);
    let start = &replay.starting_state;
    let mut places: Vec<Place> = start.objects.iter().filter(|o| o.owner > 0 && trains(o.proto_id as usize)).map(|o| {
        let [x, y, z] = o.position;
        Place {
            slot: o.owner, unit: o.proto_id as usize, id: Some(o.id), since: 0, x, z, height: Some(y.to_bits()),
            expected: y, margin: 0.0, level: true, water: false, trials: 0.0,
        }
    }).collect();
    // The game levels the ground under a building to about its mean height.
    let ground = &start.terrain;
    let (nx, nz, tile) = ((ground.tiles_x as usize).saturating_add(1), (ground.tiles_z as usize).saturating_add(1), ground.tile_size as f32);
    let mut heights = ground.exact_heights.clone();
    if heights.is_empty() || nx.checked_mul(nz) != Some(heights.len()) || !(tile > 0.0) {
        return places;
    }
    let trading_post = units.iter().position(|u| u.name == "TradingPost");
    for a in &replay.actions {
        if places.len() >= MAX_PLACES {
            break;
        }
        // The building appears in the frame after the order.
        let next = frames.list.partition_point(|f| f.0 <= a.time);
        if a.command_id == 79 && frames.list.get(next).map_or(false, |f| f.2 != 0) {
            // On a socket, which has the place and nearly the height.
            let socket = a.selected_ids.first().and_then(|id| start.objects.iter().find(|o| o.id == *id));
            if let (Some(o), Some(unit)) = (socket, trading_post) {
                let [x, y, z] = o.position;
                places.push(Place {
                    slot: a.player_slot_id, unit, id: frames.single_object(next), since: a.time, x, z, height: None,
                    expected: y, margin: 0.3, level: false, water: false, trials: 0.0,
                });
            }
        }
        if a.command_id != 3 || a.details.get("placed").and_then(|v| v.as_bool()) == Some(false) {
            continue;
        }
        let (Some([x, z]), Some(unit)) = (a.place, number(a, "proto_id").map(|p| p as usize)) else { continue };
        let Some(data) = units.get(unit).filter(|_| x > 0.0 && z > 0.0) else { continue };
        let turn = |key: &str, default: f64| number(a, key).unwrap_or(default).abs() as f32;
        let (across, along) = (turn("facing_x", 0.0), turn("facing_z", 1.0));
        let [rx, rz] = data.radius;
        let (ex, ez) = if rx == rz && (across < 0.01 || along < 0.01) { (rx, rz) } else { (across * rz + along * rx, along * rz + across * rx) };
        // The cast stops at 0 and at the largest number, also for odd values.
        let corner = |v: f32, n: usize| (v as usize).min(n - 1);
        let (x0, x1) = (corner(((x - ex) / tile).floor(), nx), corner(((x + ex) / tile).ceil(), nx));
        let (z0, z1) = (corner(((z - ez) / tile).floor(), nz), corner(((z + ez) / tile).ceil(), nz));
        let below = |heights: &[f32]| -> Vec<f32> { (x0..=x1).flat_map(|i| heights[i * nz + z0..=i * nz + z1].iter().copied()).collect() };
        let under = below(&heights);
        if under.is_empty() {
            continue;
        }
        let mean = (under.iter().map(|&h| h as f64).sum::<f64>() / under.len() as f64) as f32;
        if ex > 0.0 && !data.name.contains("Wall") && !data.name.contains("Dock") {
            for i in x0..=x1 {
                heights[i * nz + z0..=i * nz + z1].fill(mean);
            }
        }
        if trains(unit) {
            let water = data.name.contains("Dock") || data.name.contains("Port");
            places.push(Place {
                slot: a.player_slot_id, unit, id: frames.single_object(next), since: a.time, x, z, height: None,
                expected: if water { -1.0 } else { mean }, margin: 0.3, level: !water && under.iter().all(|&h| h == under[0]), water, trials: 0.0,
            });
        }
    }
    places
}

/// Which unit was ordered in which building. If the id of the building is not known, in every building of the player that has none and can make the unit.
fn candidates(replay: &ReplayData, places: &[Place]) -> Vec<Candidate> {
    let units = &replay.files.units;
    let by_id: HashMap<u32, usize> = places.iter().enumerate().filter_map(|(i, p)| Some((p.id?, i))).collect();
    let mut orders: HashMap<(usize, u32), Vec<u32>> = HashMap::new();
    let mut unknown: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for a in replay.actions.iter().filter(|a| a.command_id == 2 || (a.command_id == 3 && a.place.map_or(true, |p| p[0] <= 0.0))) {
        if a.details.get("is_spawn").and_then(|v| v.as_bool()) == Some(true) {
            continue;
        }
        let Some(unit) = number(a, "proto_id").map(|p| p as u32).filter(|&u| (u as usize) < units.len()) else { continue };
        let known: Vec<usize> = a.selected_ids.iter().filter_map(|id| by_id.get(id).copied()).collect();
        for &p in &known {
            orders.entry((p, unit)).or_default().push(a.time);
        }
        if known.is_empty() {
            let able = unknown.entry((a.player_slot_id, unit)).or_insert_with(|| {
                let name = &units[unit as usize].name;
                places.iter().enumerate().filter(|(_, p)| p.slot == a.player_slot_id && p.id.is_none() && units[p.unit].trains.contains(name)).map(|(i, _)| i).collect()
            });
            for &p in able.iter().filter(|&&p| places[p].since < a.time) {
                orders.entry((p, unit)).or_default().push(a.time);
            }
        }
    }
    let mut list: Vec<Candidate> = orders.into_iter().map(|((place, unit), mut orders)| {
        orders.sort_unstable();
        // Cards and technologies make training faster; none seen makes it more than twice as fast.
        Candidate { place, unit, orders, soonest: (units[unit as usize].train_seconds * 400.0) as u32 }
    }).collect();
    list.sort_unstable_by_key(|c| (c.place, c.unit));
    list
}

/// A height that would explain a frame: (building, height, frame, which candidate and how many).
type Vote = (u32, u32, u32, u32);

/// Finds the heights of buildings: the right one explains several frames.
struct Heights<'a> {
    frames: &'a Frames<'a>,
    maps: &'a Maps,
    candidates: &'a [Candidate],
    /// What each candidate adds at height 0.
    flat: Vec<Vec<u32>>,
    /// Sorted.
    votes: Vec<Vote>,
    /// Frames explained by a height already found.
    used: HashSet<u32>,
}

impl Heights<'_> {
    fn votes_for(&self, place: usize, height: u32) -> &[Vote] {
        let key = (place as u32, height);
        let from = self.votes.partition_point(|v| (v.0, v.1) < key);
        let n = self.votes[from..].partition_point(|v| (v.0, v.1) == key);
        &self.votes[from..from + n]
    }

    fn settle(&mut self, place: &mut Place, height: u32, frames: &[u32]) {
        place.height = Some(height);
        self.used.extend(frames);
    }

    /// From frames in which one kind of unit came out of one building.
    fn alone(&mut self, places: &mut [Place]) {
        let (list, candidates) = (&self.frames.list, self.candidates);
        let active = |i: usize, places: &[Place]| -> Vec<usize> {
            (0..candidates.len()).filter(|&c| places[candidates[c].place].height.is_none() && candidates[c].active(list[i].0, ORDER_LASTS_MS)).collect()
        };
        // Frames with few possible starts first: they cost least and prove most.
        let mut order: Vec<(usize, usize)> = self.frames.busy.iter()
            .filter(|&&i| !active(i, places).is_empty()).map(|&i| (self.frames.starts(i).len(), i)).collect();
        order.sort_unstable();
        let mut left = HEIGHT_WORK;
        // A building found in one round costs nothing in the next.
        for round in order.chunks(order.len() / ROUNDS + 1) {
            for &(starts, i) in round {
                let sum = self.frames.list[i].1;
                let active = if left == 0 || self.used.contains(&(i as u32)) { Vec::new() } else { active(i, places) };
                if active.is_empty() || !spend(&mut left, starts * BATCHES.len() * (active.len() + 4)) {
                    continue;
                }
                let starts = self.frames.starts(i);
                for m in BATCHES {
                    let Some(to_height) = &self.maps.height[m] else { continue };
                    let targets: Vec<u32> = starts.iter().map(|&s| apply(to_height, sum ^ apply(&self.maps.past[m], s))).collect();
                    for &c in &active {
                        let place = &mut places[self.candidates[c].place];
                        let own = apply(to_height, self.flat[c][m]);
                        place.trials += targets.len() as f64;
                        for h in targets.iter().map(|t| t ^ own).filter(|&h| place.may_stand_at(h)) {
                            self.votes.push((self.candidates[c].place as u32, h, i as u32, (c * (MAX_BATCH + 1) + m) as u32));
                        }
                    }
                }
            }
            self.votes.sort_unstable();
            self.votes.dedup();
            self.settle_certain(places);
        }
    }

    /// The height that explains most frames goes first, and no frame counts twice.
    fn settle_certain(&mut self, places: &mut [Place]) {
        let mut groups: Vec<(usize, u32, Vec<u32>, usize)> = Vec::new();
        for g in self.votes.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)).filter(|g| g.len() > 1) {
            let (frames, patterns) = distinct(g);
            groups.push((g[0].0 as usize, g[0].1, frames, patterns));
        }
        loop {
            groups.retain(|g| places[g.0].height.is_none());
            groups.iter_mut().for_each(|g| g.2.retain(|f| !self.used.contains(f)));
            let best = groups.iter().filter(|g| places[g.0].is_certain(g.1, g.2.len(), g.3)).max_by_key(|g| (g.2.len(), g.0, g.1)).cloned();
            let Some((place, height, frames, _)) = best else { break };
            self.settle(&mut places[place], height, &frames);
        }
    }

    /// The candidates of two buildings for the same unit.
    fn same_units(&self, a: usize, b: usize) -> Vec<(usize, usize)> {
        let of = |p: usize| (0..self.candidates.len()).filter(move |&c| self.candidates[c].place == p);
        of(a).flat_map(|x| of(b).map(move |y| (x, y))).filter(|&(x, y)| self.candidates[x].unit == self.candidates[y].unit).collect()
    }

    fn unsolved(&self, places: &[Place]) -> Vec<usize> {
        (0..places.len()).filter(|&p| places[p].height.is_none() && !places[p].water
            && self.candidates.iter().filter(|c| c.place == p).map(|c| c.orders.len()).sum::<usize>() >= 4).collect()
    }

    /// From frames in which as many units came out of another building, whose height is known.
    fn beside(&mut self, places: &mut [Place]) {
        let mut left = BESIDE_WORK;
        for b in self.unsolved(places) {
            let mut votes: Vec<Vote> = Vec::new();
            for a in 0..places.len() {
                let Some(height) = places[a].height.filter(|_| places[a].slot == places[b].slot) else { continue };
                for (x, y) in self.same_units(a, b) {
                    let (known, open) = (&self.candidates[x], &self.candidates[y]);
                    if known.shared_orders(open) == 0 {
                        continue;
                    }
                    let sums = known.sums(&places[a], height, MAX_BATCH);
                    for &i in &self.frames.busy {
                        let (time, sum, _) = self.frames.list[i];
                        if self.used.contains(&(i as u32)) || !known.active(time, ORDER_LASTS_MS) || !open.active(time, ORDER_LASTS_MS) {
                            continue;
                        }
                        let starts = self.frames.starts(i);
                        if !spend(&mut left, starts.len() * BATCHES.len() * 4) {
                            return;
                        }
                        places[b].trials += (2 * BATCHES.len() * starts.len()) as f64;
                        for m in BATCHES {
                            let Some(to_height) = &self.maps.height[m] else { continue };
                            let past = &self.maps.past;
                            for &s in &starts {
                                // The known building first, or last.
                                let rest = [sum ^ apply(&past[2 * m], s) ^ apply(&past[m], sums[m]), apply(&self.maps.before[m], sum ^ sums[m]) ^ apply(&past[m], s)];
                                for h in rest.map(|r| apply(to_height, r ^ self.flat[y][m])).into_iter().filter(|&h| places[b].may_stand_at(h)) {
                                    votes.push((b as u32, h, i as u32, (y * (MAX_BATCH + 1) + m) as u32));
                                }
                            }
                        }
                    }
                }
            }
            votes.sort_unstable();
            votes.dedup();
            let best = votes.chunk_by(|a, b| a.1 == b.1).map(|g| {
                let all = [g, self.votes_for(b, g[0].1)].concat();
                let (frames, patterns) = distinct(&all);
                (frames, g[0].1, patterns)
            }).filter(|g| places[b].is_certain(g.1, g.0.len(), g.2)).max_by_key(|g| (g.0.len(), g.1));
            if let Some((frames, height, _)) = best {
                self.settle(&mut places[b], height, &frames);
            }
        }
    }
}

/// The frames of some votes, and in how many ways they came about.
fn distinct(votes: &[Vote]) -> (Vec<u32>, usize) {
    let of = |key: fn(&Vote) -> u32| {
        let mut list: Vec<u32> = votes.iter().map(key).collect();
        list.sort_unstable();
        list.dedup();
        list
    };
    (of(|v| v.2), of(|v| v.3).len())
}

/// What some units have to add so that the frame gets its checksum, for every way it can start.
struct Targets {
    /// A bit for each lower and each upper half that occurs: rejects nearly all others at once.
    halves: Vec<[u64; 2]>,
    values: Vec<u32>,
}

impl Targets {
    fn new(past: &Map, starts: &[u32], sum: u32) -> Self {
        let values: Vec<u32> = starts.iter().map(|&s| apply(past, s) ^ sum).collect();
        let mut halves = vec![[0; 2]; 1024];
        for v in &values {
            halves[(v >> 6 & 1023) as usize][0] |= 1 << (v & 63);
            halves[(v >> 22) as usize][1] |= 1 << (v >> 16 & 63);
        }
        Targets { halves, values }
    }

    fn contains(&self, v: u32) -> bool {
        self.halves[(v >> 6 & 1023) as usize][0] >> (v & 63) & 1 == 1
            && self.halves[(v >> 22) as usize][1] >> (v >> 16 & 63) & 1 == 1 && self.values.contains(&v)
    }
}

/// Whether another player also built where this building stands, up to this time. Then nobody can tell whose units they are.
fn contested(replay: &ReplayData, places: &[Place], place: &Place, time: u32) -> bool {
    let near = |x: f32, z: f32| (x - place.x).abs() < 2.0 && (z - place.z).abs() < 2.0;
    places.iter().any(|p| p.slot != place.slot && p.since <= time && near(p.x, p.z))
        || replay.actions.iter().take_while(|a| a.time <= time)
            .any(|a| a.command_id == 3 && a.player_slot_id != place.slot && a.place.map_or(false, |p| near(p[0], p[1])))
}

/// Proven production of all players as (slot, production), by time.
pub fn find(replay: &ReplayData) -> Vec<(u32, Production)> {
    let units = &replay.files.units;
    if units.is_empty() || replay.actions.is_empty() {
        return Vec::new();
    }
    let Some(frames) = Frames::new(&replay.world_checksums) else { return Vec::new() };
    let mut places = places(replay, &frames);
    let candidates = candidates(replay, &places);
    let maps = Maps::new();
    let flat = candidates.iter().map(|c| c.sums(&places[c.place], 0, MAX_BATCH)).collect();
    let mut heights = Heights { frames: &frames, maps: &maps, candidates: &candidates, flat, votes: Vec::new(), used: HashSet::new() };
    heights.alone(&mut places);
    heights.beside(&mut places);

    let mut found = Vec::new();
    // Shipments first: villagers of a shipment look like trained ones.
    let mut explained = shipments(replay, &frames, &maps, &places, &candidates, &mut found);
    let sums: Vec<Option<Vec<u32>>> = candidates.iter().map(|c| places[c.place].height.map(|h| c.sums(&places[c.place], h, MAX_BATCH))).collect();
    let mut left = TRAINED_WORK;
    let mut left_for_pairs = PAIR_WORK;
    for &i in &frames.busy {
        let (time, sum, objects) = frames.list[i];
        if !explained.insert(i) {
            continue;
        }
        let active: Vec<(usize, &Vec<u32>)> = candidates.iter().enumerate().filter(|(_, c)| c.active(time, ORDER_LASTS_MS)).filter_map(|(c, _)| Some((c, sums[c].as_ref()?))).collect();
        if active.is_empty() {
            continue;
        }
        let starts = frames.starts(i);
        if !spend(&mut left, (starts.len() * 2 + active.len()) * BATCHES.len()) {
            break;
        }
        let ways = starts.len() * active.len();
        if ways * BATCHES.len() > MAX_WAYS {
            continue;
        }
        let pairs = objects != 0 && frames.single_object(i).is_none() && ways * active.len() * MAX_TOGETHER * MAX_TOGETHER <= MAX_WAYS_FOR_TWO;
        let targets: Vec<Targets> = (0..=MAX_BATCH).map(|m| Targets::new(&maps.past[m], if BATCHES.contains(&m) || (m <= 2 * MAX_TOGETHER && pairs) { &starts } else { &[] }, sum)).collect();
        // Each hit is one way to explain the frame: one or two groups of (candidate, number).
        let mut hits: Vec<Vec<(usize, usize)>> = Vec::new();
        for &(c, s) in &active {
            hits.extend(BATCHES.into_iter().filter(|&m| targets[m].contains(s[m])).map(|m| vec![(c, m)]));
        }
        if hits.is_empty() && pairs && spend(&mut left_for_pairs, active.len() * active.len() * MAX_TOGETHER * MAX_TOGETHER) {
            for &(a, sa) in &active {
                for m in 1..=MAX_TOGETHER {
                    let after: Vec<u32> = (0..=MAX_TOGETHER).map(|n| apply(&maps.past[n], sa[m])).collect();
                    for &(b, sb) in active.iter().filter(|x| x.0 != a) {
                        hits.extend((1..=MAX_TOGETHER).filter(|&n| targets[m + n].contains(after[n] ^ sb[n])).map(|n| vec![(a, m), (b, n)]));
                    }
                }
            }
        }
        // A building that was built again in the same place is the same to the checksum: the newer one it is.
        let meaning = |hit: &[(usize, usize)]| -> Vec<(u32, u32, usize)> {
            hit.iter().map(|&(c, m)| (places[candidates[c].place].slot, candidates[c].unit, m)).collect()
        };
        let Some(hit) = hits.iter().max_by_key(|h| h.iter().map(|g| places[candidates[g.0].place].since).max()) else { continue };
        if hits.iter().any(|h| meaning(h) != meaning(hit)) {
            continue;
        }
        for &(c, m) in hit {
            let place = &places[candidates[c].place];
            if !contested(replay, &places, place, time) {
                let unit = units[candidates[c].unit as usize].name.clone();
                found.push((place.slot, Production { time_ms: time, unit, count: m as u32, source: "trained", building_id: place.id, card: None }));
            }
        }
    }
    found.sort_by_key(|f| f.1.time_ms);
    found
}

/// Looks for the units of every shipment at the buildings of the player. Returns the frames that one explains.
fn shipments(replay: &ReplayData, frames: &Frames, maps: &Maps, places: &[Place], candidates: &[Candidate], found: &mut Vec<(u32, Production)>) -> HashSet<usize> {
    let units = &replay.files.units;
    let ids: HashMap<&str, u32> = units.iter().enumerate().map(|(i, u)| (u.name.as_str(), i as u32)).collect();
    let mut explained = HashSet::new();
    let mut left = SHIPMENT_WORK;
    for a in replay.actions.iter().filter(|a| a.command_id == 2) {
        let Some(card) = a.details.get("card_name").and_then(|v| v.as_str()) else { continue };
        let groups: Vec<(u32, u32)> = replay.files.card_units(card).iter().filter_map(|(unit, n)| Some((*ids.get(unit.as_str())?, *n))).collect();
        // Some cards list all their units, others one of several.
        let mut loads: Vec<Vec<(u32, u32)>> = groups.iter().map(|&g| vec![g]).collect();
        loads.push(groups);
        loads.sort_unstable();
        loads.dedup();
        loads.retain(|l| (1..=MAX_UNITS as u64).contains(&l.iter().map(|g| g.1 as u64).sum()));
        let done = number(a, "done_ms").map(|ms| ms as u32);
        let (from, to) = match done {
            Some(ms) => (ms.saturating_sub(1000), ms.saturating_add(1000)),
            None => (a.time.saturating_add(5000), a.time.saturating_add(150_000)),
        };
        let mut sums: Vec<(usize, usize, u32, &Vec<(u32, u32)>)> = Vec::new();
        for (p, place) in places.iter().enumerate().filter(|(_, p)| p.slot == a.player_slot_id && p.since <= to) {
            let Some(height) = place.height else { continue };
            for load in &loads {
                let made = load.iter().flat_map(|&(u, n)| (0..n).map(move |_| u));
                let sum = made.fold(0, |s, u| add_unit(s, u, place.x.to_bits(), height, place.z.to_bits()));
                sums.push((p, load.iter().map(|g| g.1 as usize).sum(), sum, load));
            }
        }
        let first = frames.busy.partition_point(|&i| frames.list[i].0 < from);
        for &i in frames.busy[first..].iter().take_while(|&&i| frames.list[i].0 <= to) {
            if sums.is_empty() || explained.contains(&i) {
                continue;
            }
            let starts = frames.starts(i);
            if !spend(&mut left, starts.len() * sums.len()) {
                return explained;
            }
            let (time, sum, _) = frames.list[i];
            let hit = sums.iter().filter(|s| places[s.0].since < time)
                .find(|&&(_, m, units, _)| starts.iter().any(|&s| apply(&maps.past[m], s) == sum ^ units));
            let Some(&(p, _, _, load)) = hit else { continue };
            explained.insert(i);
            // The same units may have been trained there. Without a proven time, only the usual 40 s tell a shipment.
            let trained = load.iter().all(|&(u, _)| candidates.iter().any(|c| c.place == p && c.unit == u && c.active(time, ORDER_LASTS_MS)));
            if done.is_none() && trained && (time - a.time).abs_diff(40_020) > 130 {
                continue;
            }
            if !contested(replay, places, &places[p], time) {
                found.extend(load.iter().map(|&(u, n)| (a.player_slot_id, Production {
                    time_ms: done.unwrap_or(time), unit: units[u as usize].name.clone(), count: n, source: "shipment", building_id: places[p].id, card: Some(card.to_string()),
                })));
            }
            break;
        }
    }
    explained
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Player, StartObject};

    const CENTER: [f32; 3] = [100.25, 3.1, 60.5];
    const BARRACKS: [f32; 2] = [140.75, 80.125];

    /// Frames of 50 ms in multiplayer. `made` has, by frame, the units made: (type, x, y, z).
    fn record(frames: usize, made: &[(usize, Vec<(u32, [f32; 3])>)]) -> Vec<(u32, u32, u32)> {
        let mut state = 12_345;
        (0..frames).map(|i| {
            (0..1 + i % 4).for_each(|_| state = draw(state));
            let last = (i as u32 * 50).saturating_sub(50);
            let sum = add(add(add(0, 50), state >> 16), last + 100);
            let units = made.iter().filter(|m| m.0 == i).flat_map(|m| &m.1);
            let sum = units.fold(sum, |s, (u, p)| add_unit(s, *u, p[0].to_bits(), p[1].to_bits(), p[2].to_bits()));
            (i as u32 * 50, sum, 0)
        }).collect()
    }

    fn order(time: u32, slot: u32, building: u32, unit: u32) -> GameAction {
        let mut a = GameAction { time, command_id: 2, player_slot_id: slot, selected_ids: vec![building], ..Default::default() };
        a.details.insert("proto_id".into(), unit.into());
        a
    }

    /// A player with a Town Center, on sloping ground.
    fn game() -> ReplayData {
        let unit = |name: &str, seconds: f32, moves: bool, trains: &[&str]| UnitData {
            name: name.into(), train_seconds: seconds, moves, radius: [4.0, 4.0], trains: trains.iter().map(|t| t.to_string()).collect(),
        };
        let mut r = ReplayData::default();
        r.files.units = vec![unit("Center", 0.0, false, &["Farmer"]), unit("Farmer", 25.0, true, &[]), unit("Barracks", 0.0, false, &["Guard"]), unit("Guard", 30.0, true, &[])];
        r.players = vec![Player { slot_id: 1, ..Default::default() }, Player { slot_id: 2, ..Default::default() }];
        r.starting_state.objects = vec![StartObject { id: 7, owner: 1, position: CENTER, ..Default::default() }];
        let ground = &mut r.starting_state.terrain;
        (ground.tiles_x, ground.tiles_z, ground.tile_size) = (100, 100, 2.0);
        ground.exact_heights = (0..101 * 101).map(|i| 2.0 + (i / 101) as f32 * 0.013 + (i % 101) as f32 * 0.007).collect();
        r
    }

    fn build(time: u32, slot: u32) -> GameAction {
        let mut a = GameAction { time, command_id: 3, player_slot_id: slot, place: Some(BARRACKS), ..Default::default() };
        a.details.insert("proto_id".into(), 2.into());
        a
    }

    fn list(r: &ReplayData) -> Vec<(u32, u32, String, u32, Option<u32>)> {
        find(r).into_iter().map(|(slot, p)| (slot, p.time_ms, p.unit, p.count, p.building_id)).collect()
    }

    #[test]
    fn undoing_and_moving_a_checksum() {
        assert_eq!(back(add(0x1234_5678, 0)), 0x1234_5678);
        let maps = Maps::new();
        for m in [1, 5, 10] {
            let after = (0..m).fold(99, |s, _| add_unit(s, 3, 4, 5, 6));
            let height_only = after ^ apply(&maps.past[m], 99) ^ (0..m).fold(0, |s, _| add_unit(s, 3, 4, 0, 6));
            assert_eq!(apply(maps.height[m].as_ref().unwrap(), height_only), 5);
            assert_eq!(apply(&maps.before[m], apply(&maps.past[m], 99)), 99);
        }
    }

    #[test]
    fn trained_units_are_found_and_others_are_not() {
        let mut r = game();
        r.actions = vec![order(5_000, 1, 7, 1)];
        r.world_checksums = record(2_000, &[(700, vec![(1, CENTER); 5]), (900, vec![(3, CENTER)]), (100, vec![(1, CENTER)])]);
        assert_eq!(list(&r), [(1, 35_000, "Farmer".into(), 5, Some(7))]);
        r.world_checksums[700].1 ^= 1;
        assert_eq!(list(&r), []);
    }

    /// The Barracks at a height near that of the ground, and the frames in which guards appear.
    fn barracks() -> ReplayData {
        let mut r = game();
        r.actions = vec![build(2_000, 1), order(10_000, 1, 99, 3)];
        // The exact height is not known to the parser; 2.0 + 70 * 0.013 + 40 * 0.007 is about right.
        let at = [BARRACKS[0], 3.194_321, BARRACKS[1]];
        r.world_checksums = record(4_000, &[(900, vec![(3, at); 5]), (1_500, vec![(3, at); 2]), (2_100, vec![(3, at)])]);
        r
    }

    #[test]
    fn the_height_of_a_building_is_found() {
        let found = list(&barracks());
        assert_eq!(found.iter().map(|f| (f.0, f.1, f.3)).collect::<Vec<_>>(), [(1, 45_000, 5), (1, 75_000, 2), (1, 105_000, 1)]);
    }

    #[test]
    fn nobody_gets_units_from_a_place_that_two_players_used() {
        let mut r = barracks();
        r.actions.insert(2, build(60_000, 2));
        assert_eq!(list(&r).iter().map(|f| f.1).collect::<Vec<_>>(), [45_000]);
        r.actions.insert(0, build(1_000, 2));
        assert_eq!(list(&r), []);
    }

    #[test]
    fn odd_values_do_no_harm() {
        let mut r = barracks();
        for place in [[f32::NAN, 5.0], [f32::INFINITY, 1e30], [1e30, f32::NAN], [1e-30, 1e-30], [4e9, 200.0]] {
            r.actions.insert(0, GameAction { place: Some(place), ..build(1_500, 1) });
        }
        r.actions.push(order(u32::MAX, 1, 7, u32::MAX));
        r.actions.push(order(u32::MAX, 1, 7, 1));
        r.starting_state.objects[0].position = [f32::NAN; 3];
        r.world_checksums.push((u32::MAX, u32::MAX, u32::MAX));
        r.world_checksums.push((0, 1, 1));
        find(&r);
        r.starting_state.terrain.tiles_x = u32::MAX;
        find(&r);
        r.starting_state.terrain.exact_heights.clear();
        find(&r);
    }
}
