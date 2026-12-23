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
use crate::ground::{follow, Site};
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
/// For units without an order. One that can be explained in more ways counts if the building made such units twice.
const MAX_WAYS_FOR_OTHERS: usize = 1 << 12;
/// Shipments usually take this long.
const SHIPMENT_MS: u32 = 40_020;
/// Buildings ordered together are looked for this long after an order.
const RECENT_MS: u32 = 240_000;
/// More buildings than this are not tried together.
const MAX_CLICKED: usize = 10;
const MAX_WAYS_FOR_MANY: usize = 1 << 19;
/// Frames without a quiet one between them, and random numbers drawn in them, up to which a frame is looked at.
const MAX_GAP: usize = 100;
const MAX_DRAWN: usize = 3000;
/// No shot flies longer.
const SHOT_FLIES_MS: u32 = 5000;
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
/// How far, in steps of a float, a height can be from the one computed.
const LAST_BITS: i64 = 16;
const HEIGHT_WORK: u64 = 120_000_000;
const COMPUTED_WORK: u64 = 100_000_000;
const BESIDE_WORK: u64 = 40_000_000;
const SHIPMENT_WORK: u64 = 50_000_000;
const TRAINED_WORK: u64 = 100_000_000;
const OTHERS_WORK: u64 = 100_000_000;
const MAX_WAYS_BESIDE: usize = 1 << 14;
/// The same if checksum 16 shows a single unit beside a shot, which rules out most chance matches.
const MAX_WAYS_CHECKED: usize = 1 << 17;
const OTHERS_NEAR_MS: u32 = 60_000;
const MANY_WORK: u64 = 50_000_000;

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
pub(crate) fn back(sum: u32) -> u32 {
    (0..4).fold(sum, |s, _| {
        let i = FIRST_BYTE[(s >> 24) as usize];
        ((s ^ TABLE[i as usize]) << 8) | i as u32
    })
}

/// A linear map of 32 bits, as a table for each byte.
pub(crate) type Map = [[u32; 256]; 4];

pub(crate) fn apply(map: &Map, v: u32) -> u32 {
    map[0][(v & 255) as usize] ^ map[1][(v >> 8 & 255) as usize] ^ map[2][(v >> 16 & 255) as usize] ^ map[3][(v >> 24) as usize]
}

pub(crate) fn linear(f: impl Fn(u32) -> u32) -> Box<Map> {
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

/// The length in the checksum is that of the frame before: the game counts time at the end of an update.
pub(crate) fn length(list: &[(u32, u32, u32)], i: usize) -> u32 {
    list[i - 1].0.wrapping_sub(if i > 1 { list[i - 2].0 } else { 0 })
}

/// Frames in which something was made, with the values that checksum 6 can start with.
pub struct Frames<'a> {
    /// Time, checksum 6 and checksum 16.
    pub(crate) list: &'a [(u32, u32, u32)],
    /// How much later the game's clock is than the time in the list.
    pub(crate) clock: u32,
    /// State of the random numbers in frames where nothing was made.
    states: Vec<Option<u32>>,
    pub(crate) busy: Vec<usize>,
    /// Frames in which one shot was fired and nothing else was made.
    shots: Vec<usize>,
    /// Checksum 6 before the random number, in frames with orders to place a building.
    after_orders: HashMap<usize, Vec<u32>>,
}

impl<'a> Frames<'a> {
    pub fn new(list: &'a [(u32, u32, u32)], in_air: &[bool]) -> Option<Self> {
        if list.len() < 200 {
            return None;
        }
        // A frame in which nothing was made holds only the three values, so its random number follows from them.
        let random = |i: usize, clock: u32| {
            Some(back(back(list[i].1) ^ list[i - 1].0.wrapping_add(clock)) ^ add(0, length(list, i))).filter(|&v| v < 0x8000)
        };
        // 35 ms in single player, 100 ms in multiplayer: the length of the first frame.
        let clock = [100, 35].into_iter().max_by_key(|&c| (1..list.len().min(2000)).filter(|&i| random(i, c).is_some()).count())?;
        let numbers: Vec<Option<u32>> = (0..list.len()).map(|i| if i == 0 { None } else { random(i, clock) }).collect();
        let states = track(&numbers);
        let busy = (3..list.len()).filter(|&i| numbers[i].is_none() && list[i].0 != list[i - 1].0).collect();
        let mut frames = Frames { list, clock, states, busy, shots: Vec::new(), after_orders: HashMap::new() };
        // A frame that made nothing but one object which is gone soon was a shot.
        let mut gone: HashMap<u32, u32> = HashMap::new();
        let mut shot = vec![false; list.len()];
        for i in (1..list.len()).rev() {
            let Some(id) = frames.single_object(i) else { continue };
            shot[i] = in_air.get(i) == Some(&true) && gone.get(&id).map_or(false, |&t| t < list[i].0.saturating_add(SHOT_FLIES_MS));
            gone.insert(id, list[i].0);
        }
        (frames.shots, frames.busy) = frames.busy.iter().partition(|&&i| shot[i]);
        Some(frames)
    }

    /// Takes note of what orders to place a building did: nothing else was made in the frames they explain.
    pub(crate) fn know(&mut self, orders: &crate::build_checksum::Found) {
        self.busy.retain(|i| !orders.closed.contains(i));
        self.shots.retain(|i| !orders.closed.contains(i));
        self.after_orders = orders.open.clone();
    }

    /// Checksum 6 after its first three values, for every random number that the frame can have.
    pub(crate) fn starts(&self, i: usize) -> Vec<u32> {
        let time = self.list[i - 1].0.wrapping_add(self.clock);
        let usual = [add(0, length(self.list, i))];
        // Orders to place a building add their record before the random number.
        let before = self.after_orders.get(&i).filter(|s| !s.is_empty()).map_or(&usual[..], |s| s);
        let numbers = self.numbers(i);
        before.iter().flat_map(|&s| numbers.iter().map(move |&r| add(add(s, r), time))).collect()
    }

    /// What checksum 6 can be before the random number, if nothing was made after it.
    pub(crate) fn ends(&self, i: usize, scramble: u32) -> Vec<u32> {
        let end = back(self.list[i].1 ^ scramble) ^ self.list[i - 1].0.wrapping_add(self.clock);
        self.numbers(i).into_iter().map(|r| back(end) ^ r).collect()
    }

    /// Whether nothing was made and no order did anything.
    pub(crate) fn is_quiet(&self, i: usize) -> bool {
        self.states[i].is_some()
    }

    /// The random numbers that the frame can have.
    fn numbers(&self, i: usize) -> Vec<u32> {
        let Some(mut state) = self.states[i.saturating_sub(MAX_GAP)..i].iter().rev().find_map(|s| *s) else { return Vec::new() };
        let end = self.states[i + 1..].iter().take(MAX_GAP).find_map(|s| *s);
        let mut numbers: Vec<u32> = Vec::new();
        for n in 0..MAX_DRAWN {
            state = draw(state);
            if Some(state) == end {
                break;
            }
            // Without the state after the frame, only the likely ones.
            if n < 300 || end.is_some() {
                numbers.push(state >> 16);
            }
            if n + 1 == MAX_DRAWN {
                numbers.truncate(300);
            }
        }
        numbers.sort_unstable();
        numbers.dedup();
        numbers
    }

    /// The object of a frame with a single object event.
    pub(crate) fn single_object(&self, i: usize) -> Option<u32> {
        let id = back(self.list.get(i)?.2) ^ add(0, LABEL);
        (id & 0x3FFFF < 8000 && id >> 18 < 500 && object_event(id) == self.list[i].2).then_some(id)
    }
}

/// Follows the state of the random numbers through the game, from the numbers of the frames that show one.
fn track(numbers: &[Option<u32>]) -> Vec<Option<u32>> {
    /// Random numbers drawn between two quiet frames: at most, and up to how many another state is unlikely to fit.
    const MAX_STEPS: u32 = 30_000;
    const SURE_STEPS: u32 = 200;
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
            // Usually the first state that shows the number is right. After many steps it can be another one that
            // happens to: then the number after it does not follow soon.
            let mut best: Option<(u32, u32)> = None;
            let mut n = 0;
            while n < MAX_STEPS && best.map_or(true, |b| n < b.0) {
                state = draw(state);
                n += 1;
                if state >> 16 != shown[next].1 {
                    continue;
                }
                let more = match shown.get(next + 1).filter(|_| n > SURE_STEPS) {
                    Some(after) => std::iter::successors(Some(draw(state)), |&s| Some(draw(s))).take(MAX_STEPS as usize).position(|s| s >> 16 == after.1).map_or(MAX_STEPS, |p| p as u32),
                    None => 0,
                };
                if best.map_or(true, |b| n + more < b.0) {
                    best = Some((n + more, state));
                }
            }
            if !spend(&mut left, n as usize) {
                break;
            }
            let Some((_, found)) = best else {
                // Lost: start again here.
                at = next;
                continue 'start;
            };
            state = found;
            states[shown[next].0] = Some(state);
        }
        break;
    }
    states
}

/// A building that makes units.
#[derive(Clone)]
struct Place {
    /// Number of the building; one whose height changed is in the list more than once.
    building: usize,
    slot: u32,
    /// Id of the building's own type.
    unit: usize,
    id: Option<u32>,
    since: u32,
    x: f32,
    z: f32,
    /// The bits of the height. The start of the recording has it, else it must be found.
    height: Option<u32>,
    /// Whether the height was found with the checksums.
    found: bool,
    /// Heights computed from the ground at which no unit was seen yet.
    possible: Vec<u32>,
    /// About how high it stands, from the ground below it.
    expected: f32,
    margin: f32,
    /// On level ground the height is that of the ground, or only a little off.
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
        (h - self.expected).abs() <= self.margin && (ordinal(h) - ordinal(self.expected)).abs() < FLOATS_AROUND
    }

    /// Whether a height that fits so many frames, in so many ways, cannot be chance.
    fn is_certain(&self, height: u32, frames: usize, patterns: usize) -> bool {
        const ALL: f64 = 4_294_967_296.0;
        let off = (f32::from_bits(height) - self.expected).abs();
        // Heights at least as close to the expected one.
        let as_close = if self.water { 33.0 } else { (ordinal(self.expected + off) - ordinal(self.expected - off)) as f64 + 1.0 };
        // One of those computed from the ground, but for the last bits.
        let is_computed = |h: &u32| (ordinal(f32::from_bits(*h)) - ordinal(f32::from_bits(height))).abs() <= LAST_BITS;
        let as_close = if self.possible.iter().any(is_computed) { as_close.min((2 * LAST_BITS + 1) as f64 * self.possible.len() as f64) } else { as_close };
        // The trials that gave the same height can be chosen in many ways, but their order does not count.
        let chance = (1..=frames).fold(as_close, |c, n| c * self.trials / ALL / n as f64);
        // Units made elsewhere again and again also give the same wrong height each time, if a plausible one by rare chance.
        let share = as_close / ALL;
        frames >= 2 && chance < 0.0002 && (share < 0.0002 || (frames >= 3 && patterns >= 2 && share < 0.0014))
    }
}

/// A unit ordered in a building.
#[derive(Clone)]
struct Candidate {
    place: usize,
    unit: u32,
    /// The units of an army that is ordered as one, else empty.
    army: Vec<u32>,
    /// Times of the orders, sorted.
    orders: Vec<u32>,
    /// Shortest and longest time from an order to the unit.
    soonest: u32,
    latest: u32,
    /// The units of a card, with the time of the shipment.
    card: bool,
    /// Numbers that can come at once, as bits.
    sizes: u16,
}

/// Numbers in which a unit comes that nobody ordered.
const ANY_SIZE: u16 = 1 << 1 | 1 << 2 | 1 << 3 | 1 << 4 | 1 << 5 | 1 << 10;

/// Numbers in which a player's building trains a unit.
fn sizes(replay: &ReplayData, slot: u32, unit: &UnitData) -> u16 {
    let civ = replay.players.iter().find(|p| p.slot_id == slot).and_then(|p| replay.files.civ(p.civ_id)).unwrap_or("");
    let bit = |n: u32| if BATCHES.contains(&(n as usize)) { 1u16 << n } else { 0 };
    let block = replay.files.blocks.get(&(civ.to_string(), unit.name.clone())).map_or(0, |&n| bit(n));
    if block != 0 {
        block
    } else if unit.alone {
        bit(1)
    } else {
        (1..=5).fold(unit.batch.map_or(0, bit), |s, n| s | bit(n))
    }
}

impl Candidate {
    fn active(&self, time: u32) -> bool {
        let before = self.orders.partition_point(|o| o.saturating_add(self.soonest) <= time);
        before > 0 && time < self.orders[before - 1].saturating_add(self.latest)
    }

    /// Orders of the same unit in both buildings at the same moment.
    fn shared_orders(&self, other: &Candidate) -> usize {
        self.orders.iter().filter(|&&o| {
            let i = other.orders.partition_point(|&t| t.saturating_add(ONE_CLICK_MS) <= o);
            other.orders.get(i).map_or(false, |&t| t < o.saturating_add(ONE_CLICK_MS))
        }).count()
    }

    /// What 0 to 10 of these units add to the checksum, if that many can come at once.
    fn sums(&self, place: &Place, height: u32) -> Vec<Option<u32>> {
        let mut sum = 0;
        let mut sums = vec![None; MAX_BATCH + 1];
        for m in 1..=MAX_BATCH.min(if self.army.is_empty() { MAX_BATCH } else { self.army.len() }) {
            sum = add_unit(sum, *self.army.get(m - 1).unwrap_or(&self.unit), place.x.to_bits(), height, place.z.to_bits());
            if if self.army.is_empty() { self.sizes >> m & 1 == 1 } else { m == self.army.len() } {
                sums[m] = Some(sum);
            }
        }
        sums
    }

    /// The units in m of these.
    fn made(&self, m: usize) -> Vec<(u32, u32)> {
        if self.army.is_empty() {
            return vec![(self.unit, m as u32)];
        }
        self.army.chunk_by(|a, b| a == b).map(|g| (g[0], g.len() as u32)).collect()
    }
}

fn number(a: &GameAction, key: &str) -> Option<f64> {
    a.details.get(key).and_then(|v| v.as_f64())
}

/// Every building that can make units, from the start of the recording and from the orders.
fn places(replay: &ReplayData, frames: &Frames) -> Vec<Place> {
    let mut places = all_places(replay, frames);
    places.iter_mut().enumerate().for_each(|(i, p)| p.building = i);
    places
}

fn all_places(replay: &ReplayData, frames: &Frames) -> Vec<Place> {
    let units = &replay.files.units;
    let trains = |u: usize| units.get(u).map_or(false, |u: &UnitData| !u.trains.is_empty() && !u.moves);
    // Shipments can also be sent to a building that makes nothing, such as an Outpost.
    let points: HashSet<u32> = replay.actions.iter().filter(|a| a.command_id == 61).filter_map(|a| number(a, "entity_id")).map(|id| id as u32).collect();
    let start = &replay.starting_state;
    let mut places: Vec<Place> = start.objects.iter().filter(|o| o.owner > 0 && (trains(o.proto_id as usize) || points.contains(&o.id))).map(|o| {
        let [x, y, z] = o.position;
        Place {
            building: 0, slot: o.owner, unit: o.proto_id as usize, id: Some(o.id), since: 0, x, z, height: Some(y.to_bits()),
            expected: y, margin: 0.0, level: true, water: false, trials: 0.0, found: false, possible: Vec::new(),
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
                let id = number(a, "building_id").map(|id| id as u32).or_else(|| frames.single_object(next));
                places.push(Place {
                    building: 0, slot: a.player_slot_id, unit, id, since: a.time, x, z, height: None,
                    expected: y, margin: 0.3, level: false, water: false, trials: 0.0, found: true, possible: Vec::new(),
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
        if trains(unit) || frames.single_object(next).is_some_and(|id| points.contains(&id)) {
            let id = a.details.get("building_id").and_then(|v| v.as_u64()).map(|id| id as u32).or_else(|| frames.single_object(next));
            let water = data.name.contains("Dock") || data.name.contains("Port");
            places.push(Place {
                building: 0, slot: a.player_slot_id, unit, id, since: a.time, x, z, height: None,
                expected: if water { -1.0 } else { mean }, margin: 0.3, level: !water && under.iter().all(|&h| h == under[0]), water, trials: 0.0, found: true,
                // Without level ground it stands at the height of the click.
                possible: a.height_and_facing.map(|h| h[0].to_bits()).filter(|_| !data.levels_ground).into_iter().collect(),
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
        if known.len() < a.selected_ids.len() || known.is_empty() {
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
        let army = replay.files.armies.get(&units[unit as usize].name).map_or(Vec::new(), |a| {
            a.iter().filter_map(|(u, n)| Some((units.iter().position(|d| d.name == *u)? as u32, *n))).flat_map(|(u, n)| (0..n.min(20)).map(move |_| u)).collect()
        });
        Candidate { place, unit, army, orders, soonest: (units[unit as usize].train_seconds * 400.0) as u32, latest: ORDER_LASTS_MS, card: false, sizes: sizes(replay, places[place].slot, &units[unit as usize]) }
    }).collect();
    // Shipments show the height of the building they were sent to.
    for a in replay.actions.iter().filter(|a| a.command_id == 2) {
        let Some(card) = a.details.get("card_name").and_then(|v| v.as_str()) else { continue };
        let arrival = number(a, "done_ms").map_or(a.time.saturating_add(SHIPMENT_MS), |ms| ms as u32);
        let mut points: Vec<usize> = Vec::new();
        for kind in ["military", "economic"] {
            let last = replay.actions.iter().take_while(|p| p.time <= arrival).filter(|p| p.command_id == 61 && p.player_slot_id == a.player_slot_id
                && p.details.get("shipment_type_name").and_then(|v| v.as_str()).map_or(true, |k| k == kind || k == "both")).last();
            points.extend(last.and_then(|p| by_id.get(&(number(p, "entity_id")? as u32))).copied());
        }
        points.sort_unstable();
        points.dedup();
        for load in loads(replay, card).into_iter().filter(|l| l.iter().map(|g| g.1 as usize).sum::<usize>() <= MAX_BATCH) {
            let army: Vec<u32> = load.iter().flat_map(|&(u, n)| (0..n).map(move |_| u)).collect();
            // Also where the height is known: it may change later.
            list.extend(points.iter().filter(|&&p| places[p].height.is_none() || !places[p].found).map(|&place| Candidate {
                place, unit: army[0], army: army.clone(), orders: vec![arrival.saturating_sub(300)], soonest: 0, latest: 600, card: true, sizes: ANY_SIZE,
            }));
        }
    }
    list.sort_by(|a, b| (a.place, a.unit).cmp(&(b.place, b.unit)));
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
    flat: Vec<Vec<Option<u32>>>,
    /// Sorted.
    votes: Vec<Vote>,
    /// Frames explained by a height already found.
    used: HashSet<u32>,
    /// More heights of buildings that have one: building, height.
    more: Option<Vec<(usize, u32)>>,
}

impl Heights<'_> {
    fn votes_for(&self, place: usize, height: u32) -> &[Vote] {
        let key = (place as u32, height);
        let from = self.votes.partition_point(|v| (v.0, v.1) < key);
        let n = self.votes[from..].partition_point(|v| (v.0, v.1) == key);
        &self.votes[from..from + n]
    }

    /// Whether most units of some votes came faster than a building can train them. One who stands still and
    /// shoots every three seconds also gives the same height again and again.
    fn too_fast(&self, votes: &[Vote]) -> bool {
        let mut last: HashMap<usize, u32> = HashMap::new();
        let (mut fast, mut slow) = (0, 0);
        for v in votes {
            let c = v.3 as usize / (MAX_BATCH + 1);
            let time = self.frames.list[v.2 as usize].0;
            match last.insert(c, time) {
                Some(t) if time - t < self.candidates[c].soonest => fast += 1,
                Some(_) => slow += 1,
                None => {}
            }
        }
        fast > slow
    }

    fn settle(&mut self, place: &mut Place, height: u32, frames: &[u32]) {
        place.height = Some(height);
        self.used.extend(frames);
    }

    /// The ground under a building, and with it the height of its units, changes when something is built beside it.
    /// Every other height that explains some frames becomes a place of its own.
    fn changed(&mut self, places: &mut Vec<Place>, candidates: &mut Vec<Candidate>) {
        let mut again: Vec<Place> = places.iter().map(|p| match p.height {
            Some(h) if !p.water => Place { expected: f32::from_bits(h), margin: 0.5, level: false, height: None, trials: 0.0, ..p.clone() },
            // Not searched here.
            _ => Place { height: Some(0), ..p.clone() },
        }).collect();
        self.more = Some(Vec::new());
        self.votes.clear();
        self.alone(&mut again);
        for (place, height) in self.more.take().unwrap_or_default() {
            if places.iter().any(|p| p.building == place && p.height == Some(height)) {
                continue;
            }
            candidates.extend(self.candidates.iter().filter(|c| c.place == place).map(|c| Candidate { place: places.len(), ..c.clone() }));
            places.push(Place { height: Some(height), found: true, possible: Vec::new(), ..places[place].clone() });
        }
    }

    /// Of the heights computed from the ground, those at which units came out. One frame is enough, as there are few.
    /// Returns those of buildings that have another one already.
    fn computed(&mut self, replay: &ReplayData, places: &mut [Place]) -> Vec<(usize, u32)> {
        let units = &replay.files.units;
        let ids: HashMap<&str, u32> = units.iter().enumerate().map(|(i, u)| (u.name.as_str(), i as u32)).collect();
        let mut left = COMPUTED_WORK;
        let mut more: Vec<(usize, u32)> = Vec::new();
        // What one unit of each kind adds: units without an order come alone.
        let single: Vec<(usize, u32, u32)> = places.iter().enumerate().flat_map(|(p, place)| {
            units[place.unit].trains.iter().filter_map(|t| ids.get(t.as_str())).flat_map(move |&u| place.possible.iter().map(move |&h| (p, h, add_unit(0, u, place.x.to_bits(), h, place.z.to_bits()))))
        }).collect();
        let ordered: Vec<(usize, u32, Vec<Option<u32>>)> = self.candidates.iter().enumerate().flat_map(|(c, candidate)| {
            let place = &places[candidate.place];
            // Frames that the known height explains say nothing about others.
            place.possible.iter().copied().chain(place.height).map(move |h| (c, h, candidate.sums(place, h)))
        }).collect();
        for &i in &self.frames.busy {
            let (time, sum, _) = self.frames.list[i];
            let active: Vec<&(usize, u32, Vec<Option<u32>>)> = ordered.iter().filter(|o| self.candidates[o.0].active(time)).collect();
            let alone = self.frames.single_object(i).is_some();
            if active.is_empty() && !alone {
                continue;
            }
            let starts = self.frames.starts(i);
            if !spend(&mut left, (starts.len() * 2 + active.len()) * BATCHES.len() + if alone { single.len() } else { 0 }) {
                break;
            }
            if starts.len() * active.len() > MAX_WAYS {
                continue;
            }
            let mut hits: Vec<(usize, u32)> = Vec::new();
            for m in 1..=if alone { 1 } else { MAX_BATCH } {
                if m > 1 && active.iter().all(|o| o.2[m].is_none()) {
                    continue;
                }
                let targets = Targets::new(&self.maps.past[m], &starts, sum);
                hits.extend(active.iter().filter(|o| o.2[m].is_some_and(|s| targets.contains(s))).map(|o| (self.candidates[o.0].place, o.1)));
                if alone {
                    hits.extend(single.iter().filter(|s| places[s.0].since < time && targets.contains(s.2)).map(|s| (s.0, s.1)));
                }
            }
            for (p, h) in hits {
                if places[p].height.is_none() {
                    places[p].height = Some(h);
                    places[p].found = false;
                } else if places[p].height == Some(h) {
                    self.used.insert(i as u32);
                } else if !more.contains(&(p, h)) {
                    more.push((p, h));
                }
            }
        }
        more
    }

    /// From frames in which one kind of unit came out of one building.
    fn alone(&mut self, places: &mut [Place]) {
        let (list, candidates) = (&self.frames.list, self.candidates);
        let active = |i: usize, places: &[Place]| -> Vec<usize> {
            (0..candidates.len()).filter(|&c| places[candidates[c].place].height.is_none() && candidates[c].active(list[i].0)).collect()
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
                for m in 1..=MAX_BATCH {
                    let Some(to_height) = self.maps.height[m].as_ref().filter(|_| active.iter().any(|&c| self.flat[c][m].is_some())) else { continue };
                    let targets: Vec<u32> = starts.iter().map(|&s| apply(to_height, sum ^ apply(&self.maps.past[m], s))).collect();
                    for &c in &active {
                        let place = &mut places[self.candidates[c].place];
                        let Some(own) = self.flat[c][m].map(|f| apply(to_height, f)) else { continue };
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
        for g in self.votes.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)).filter(|g| g.len() > 1 && !self.too_fast(g)) {
            let (frames, patterns) = distinct(g);
            groups.push((g[0].0 as usize, g[0].1, frames, patterns));
        }
        loop {
            groups.retain(|g| places[g.0].height.is_none());
            groups.iter_mut().for_each(|g| g.2.retain(|f| !self.used.contains(f)));
            let best = groups.iter().filter(|g| places[g.0].is_certain(g.1, g.2.len(), g.3)).max_by_key(|g| (g.2.len(), g.0, g.1)).cloned();
            let Some((place, height, frames, _)) = best else { break };
            if let Some(more) = &mut self.more {
                if !more.contains(&(place, height)) {
                    more.push((place, height));
                }
                self.used.extend(&frames);
                continue;
            }
            self.settle(&mut places[place], height, &frames);
        }
    }

    fn unsolved(&self, places: &[Place]) -> Vec<usize> {
        (0..places.len()).filter(|&p| places[p].height.is_none() && !places[p].water
            && self.candidates.iter().filter(|c| c.place == p).map(|c| c.orders.len()).sum::<usize>() >= 4).collect()
    }

    /// From frames in which as many units came out of other buildings, whose height is known, that were ordered with the same click.
    /// Units come in the order in which the buildings were built.
    fn beside(&mut self, places: &mut [Place]) {
        let mut left = BESIDE_WORK;
        for b in self.unsolved(places) {
            let mut votes: Vec<Vote> = Vec::new();
            for (y, open) in self.candidates.iter().enumerate().filter(|c| c.1.place == b && c.1.army.is_empty()) {
                // The same unit in the other buildings: (building, what 0 to 10 of them add).
                let others: Vec<(usize, Vec<Option<u32>>)> = self.candidates.iter().filter(|c| c.unit == open.unit && c.army.is_empty()).filter_map(|c| {
                    let place = &places[c.place];
                    let height = place.height.filter(|_| place.slot == places[b].slot && place.building != places[b].building)?;
                    (c.shared_orders(open) > 0).then(|| (place.building, c.sums(place, height)))
                }).collect();
                if others.is_empty() {
                    continue;
                }
                for &i in &self.frames.busy {
                    let (time, sum, _) = self.frames.list[i];
                    if self.used.contains(&(i as u32)) || self.frames.single_object(i).is_some() || !open.orders.iter().any(|&o| o < time && time - o < RECENT_MS) {
                        continue;
                    }
                    let starts = self.frames.starts(i);
                    for m in 1..=MAX_TOGETHER {
                        let (Some(to_height), Some(flat)) = (&self.maps.height[m], self.flat[y][m]) else { continue };
                        // Some of the buildings before this one, then some of those after it: (last building, checksum).
                        let mut before: Vec<(usize, usize, u32)> = vec![(0, 0, 0)];
                        let mut after: Vec<(usize, u32)> = vec![(usize::MAX, sum)];
                        for (building, sums) in others.iter().filter(|o| o.0 < places[b].building) {
                            let Some(own) = sums[m] else { continue };
                            let next: Vec<_> = before.iter().filter(|x| (x.0 < *building || x.1 == 0) && x.1 < 4).map(|x| (*building, x.1 + 1, apply(&self.maps.past[m], x.2) ^ own)).collect();
                            before.extend(next);
                        }
                        for (building, sums) in others.iter().rev().filter(|o| o.0 > places[b].building) {
                            let Some(own) = sums[m] else { continue };
                            let next: Vec<_> = after.iter().filter(|x| x.0 > *building).map(|x| (*building, apply(&self.maps.before[m], x.1 ^ own))).collect();
                            after.extend(next);
                        }
                        let ways = starts.len() * (before.len() * after.len() - 1);
                        if ways > MAX_WAYS {
                            continue;
                        }
                        if !spend(&mut left, ways * 3) {
                            return;
                        }
                        places[b].trials += ways as f64;
                        for x in &before {
                            let past = &self.maps.past[(x.1 + 1) * m];
                            let own = apply(&self.maps.past[m], x.2) ^ flat;
                            for (k, end) in after.iter().enumerate().filter(|(k, _)| x.1 > 0 || *k > 0) {
                                let _ = k;
                                for &s in &starts {
                                    let h = apply(to_height, apply(past, s) ^ own ^ end.1);
                                    if places[b].may_stand_at(h) {
                                        votes.push((b as u32, h, i as u32, (y * (MAX_BATCH + 1) + m) as u32));
                                    }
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
                (frames, g[0].1, patterns, self.too_fast(&all))
            }).filter(|g| !g.3 && places[b].is_certain(g.1, g.0.len(), g.2)).max_by_key(|g| (g.0.len(), g.1));
            if let Some((frames, height, _, _)) = best {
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

/// Units that came without an order that is known, such as those of a bonus or a card: any that the player ordered
/// anywhere or got by a card, or that the building can make, in any of the player's buildings whose height is known.
fn others(replay: &ReplayData, places: &[Place], candidates: &mut Vec<Candidate>) {
    let kinds = kinds(replay, places, candidates);
    let ids: HashMap<&str, u32> = replay.files.units.iter().enumerate().map(|(i, u)| (u.name.as_str(), i as u32)).collect();
    for (p, place) in places.iter().enumerate().filter(|p| p.1.height.is_some()) {
        let mut here: Vec<u32> = kinds.iter().filter(|k| k.0 == place.slot).map(|k| k.1).collect();
        here.extend(replay.files.units[place.unit].trains.iter().filter_map(|name| ids.get(name.as_str()).copied()));
        here.sort_unstable();
        here.dedup();
        candidates.extend(here.into_iter().map(|unit| Candidate { place: p, unit, army: Vec::new(), orders: Vec::new(), soonest: 0, latest: 0, card: false, sizes: ANY_SIZE }));
    }
}

/// The card or the technology of an order, such as that of a politician.
fn brings_units(a: &GameAction) -> Option<&str> {
    a.details.get(if a.command_id == 2 { "card_name" } else if a.command_id == 1 { "tech_name" } else { return None })?.as_str()
}

/// (Player, unit) for every unit that a player ordered or got by a card.
fn kinds(replay: &ReplayData, places: &[Place], candidates: &[Candidate]) -> Vec<(u32, u32)> {
    let units = &replay.files.units;
    let ids: HashMap<&str, u32> = units.iter().enumerate().map(|(i, u)| (u.name.as_str(), i as u32)).collect();
    let mut kinds: HashSet<(u32, u32)> = HashSet::new();
    for c in candidates.iter() {
        kinds.extend(c.made(1).iter().map(|m| (places[c.place].slot, m.0)));
    }
    for (a, card) in replay.actions.iter().filter_map(|a| Some((a, brings_units(a)?))) {
        kinds.extend(replay.files.card_units(card).iter().filter_map(|u| Some((a.player_slot_id, *ids.get(u.0.as_str())?))));
    }
    let mut kinds: Vec<(u32, u32)> = kinds.into_iter().collect();
    // Germans get some with their shipments.
    if let Some(&uhlan) = ids.get("Uhlan") {
        kinds.extend(replay.players.iter().filter(|p| p.civ_name == "Germans").map(|p| (p.slot_id, uhlan)));
    }
    kinds.sort_unstable();
    kinds.dedup();
    kinds
}

/// The same unit from several buildings that were ordered with one click, which often finish in the same frame. They come in
/// the order in which the buildings were built. First as many from each building, then any numbers.
fn one_click(maps: &Maps, places: &[Place], candidates: &[Candidate], active: &[(usize, &Vec<Option<u32>>)], starts: &[u32], sum: u32, time: u32, left: &mut u64) -> Vec<Vec<(usize, usize)>> {
    type Part = (Vec<(usize, usize)>, u32);
    let mut groups: HashMap<(u32, u32), Vec<(usize, &Vec<Option<u32>>)>> = HashMap::new();
    for &(c, s) in active {
        let recent = candidates[c].orders.iter().any(|&o| o < time && time - o < RECENT_MS);
        if recent && candidates[c].army.is_empty() {
            groups.entry((places[candidates[c].place].slot, candidates[c].unit)).or_default().push((c, s));
        }
    }
    let mut groups: Vec<_> = groups.into_iter().filter(|g| g.1.len() > 1).collect();
    groups.sort_unstable_by_key(|g| g.0);
    let mut hits = Vec::new();
    for (_, mut group) in groups {
        group.sort_by_key(|g| places[candidates[g.0].place].building);
        let mut buildings: Vec<&[(usize, &Vec<Option<u32>>)]> = group.chunk_by(|a, b| places[candidates[a.0].place].building == places[candidates[b.0].place].building).collect();
        buildings.retain(|b| buildings_share(b, &group, candidates));
        if !(2..=MAX_CLICKED).contains(&buildings.len()) {
            continue;
        }
        let (first, second) = buildings.split_at(buildings.len() / 2);
        // Every choice of some of these buildings with numbers of units, and what is left of a checksum before or after them.
        let choices = |list: &[&[(usize, &Vec<Option<u32>>)]], numbers: &[usize]| -> Vec<Part> {
            let mut all: Vec<Part> = vec![(Vec::new(), 0)];
            for b in list {
                for i in 0..all.len() {
                    for (&(c, s), &m) in b.iter().flat_map(|o| numbers.iter().map(move |m| (o, m))) {
                        let (Some(s), (parts, before)) = (s[m], &all[i]) else { continue };
                        let next = (parts.iter().copied().chain([(c, m)]).collect(), apply(&maps.past[m], *before) ^ s);
                        all.push(next);
                    }
                }
            }
            all
        };
        let size = |p: &Part| p.0.iter().map(|g| g.1).sum::<usize>();
        let equal = [[1], [2], [3], [4], [5]];
        let any: &[usize] = &[1, 2, 3, 4, 5];
        for numbers in equal.iter().map(|n| &n[..]).chain([any]) {
            let ways = |list: &[&[(usize, &Vec<Option<u32>>)]]| list.iter().map(|b| b.len() * numbers.len() + 1).product::<usize>();
            let (f, b) = (ways(first), ways(second));
            if f.saturating_mul(b).saturating_mul(starts.len()) > MAX_WAYS_FOR_MANY || !hits.is_empty() || !spend(left, 8 * f * starts.len() + 8 * b) {
                break;
            }
            let ends = choices(second, numbers);
            // The checksum before the second half.
            let ends: HashMap<u32, &Part> = ends.iter().map(|e| ((e.0.iter().rev()).fold(sum, |v, &(c, m)| {
                let own = active.iter().find(|a| a.0 == c).and_then(|a| a.1[m]).unwrap_or(0);
                apply(&maps.before[m], v ^ own)
            }), e)).collect();
            for begin in choices(first, numbers) {
                let past = &maps.past[size(&begin).min(MAX_UNITS)];
                for &s in starts {
                    if let Some(end) = ends.get(&(apply(past, s) ^ begin.1)).filter(|e| e.0.len() + begin.0.len() > 1) {
                        hits.push(begin.0.iter().chain(&end.0).copied().collect());
                    }
                }
            }
        }
    }
    hits
}

/// Whether one of the other buildings got an order for the same unit with the same click.
fn buildings_share(building: &[(usize, &Vec<Option<u32>>)], group: &[(usize, &Vec<Option<u32>>)], candidates: &[Candidate]) -> bool {
    let own = &candidates[building[0].0];
    group.iter().any(|g| building.iter().all(|b| b.0 != g.0) && own.shared_orders(&candidates[g.0]) > 0)
}

/// Whether another player also built where this building stands, up to this time. Then nobody can tell whose units they are.
fn contested(replay: &ReplayData, places: &[Place], place: &Place, time: u32) -> bool {
    contested_at(replay, places, place.slot, place.x, place.z, time)
}

fn contested_at(replay: &ReplayData, places: &[Place], slot: u32, at_x: f32, at_z: f32, time: u32) -> bool {
    let near = |x: f32, z: f32| (x - at_x).abs() < 2.0 && (z - at_z).abs() < 2.0;
    places.iter().any(|p| p.slot != slot && p.since <= time && near(p.x, p.z))
        || replay.actions.iter().take_while(|a| a.time <= time)
            .any(|a| a.command_id == 3 && a.player_slot_id != slot && a.place.map_or(false, |p| near(p[0], p[1])))
}

fn is_site(s: &Site, p: &Place) -> bool {
    (s.slot, s.unit, s.placed_ms, s.x.to_bits(), s.z.to_bits()) == (p.slot, p.unit, p.since, p.x.to_bits(), p.z.to_bits())
}

/// Proven production of all players as (slot, production), by time.
pub fn find(replay: &ReplayData, frames: Frames) -> Vec<(u32, Production)> {
    find_all(replay, frames).0
}

/// Proven production, and the constructions that were followed on the way.
pub fn find_all(replay: &ReplayData, frames: Frames) -> (Vec<(u32, Production)>, Vec<Site>) {
    let units = &replay.files.units;
    if units.is_empty() || replay.actions.is_empty() {
        return Default::default();
    }
    let mut places = places(replay, &frames);
    let sites = follow(replay, &frames);
    for p in places.iter_mut() {
        let Some(s) = sites.iter().find(|s| is_site(s, p)) else { continue };
        if let (None, Some(h)) = (p.height, s.height) {
            (p.height, p.found) = (Some(h.to_bits()), false);
        }
        p.possible = s.heights.iter().map(|h| h.1).chain(s.unsure.iter().copied()).map(f32::to_bits).filter(|&h| Some(h) != p.height).collect();
        p.possible.sort_unstable();
        p.possible.dedup();
    }
    let candidates = candidates(replay, &places);
    let maps = Maps::new();
    let flat = candidates.iter().map(|c| c.sums(&places[c.place], 0)).collect();
    let mut heights = Heights { frames: &frames, maps: &maps, candidates: &candidates, flat, votes: Vec::new(), used: HashSet::new(), more: None };
    let more = heights.computed(replay, &mut places);
    heights.alone(&mut places);
    heights.beside(&mut places);
    let mut all_candidates = candidates.clone();
    let votes = heights.votes.clone();
    // One computed from the ground is better than none.
    for p in places.iter_mut().filter(|p| p.height.is_none()) {
        p.height = sites.iter().find(|s| is_site(s, p)).and_then(|s| Some(s.heights.last()?.1.to_bits()));
    }
    for (place, height) in more {
        all_candidates.extend(candidates.iter().filter(|c| c.place == place).map(|c| Candidate { place: places.len(), ..c.clone() }));
        places.push(Place { height: Some(height), possible: Vec::new(), ..places[place].clone() });
    }
    // Level ground has a known height.
    places.iter_mut().filter(|p| p.level && p.height.is_none()).for_each(|p| p.height = Some(p.expected.to_bits()));
    heights.changed(&mut places, &mut all_candidates);
    let candidates = all_candidates;
    // With more heights known, more buildings can be compared with others.
    let flat = candidates.iter().map(|c| c.sums(&places[c.place], 0)).collect();
    let mut heights = Heights { frames: &frames, maps: &maps, candidates: &candidates, flat, votes, used: heights.used, more: None };
    heights.beside(&mut places);
    heights.beside(&mut places);
    let mut candidates = candidates.clone();
    let ordered = candidates.len();
    others(replay, &places, &mut candidates);
    // For each of them, the numbers that are likely: any if the building can make the unit, else those on a card.
    let mut on_cards: HashSet<(u32, u32, usize)> = HashSet::new();
    for (a, card) in replay.actions.iter().filter_map(|a| Some((a, brings_units(a)?))) {
        on_cards.extend(loads(replay, card).iter().flatten().map(|&(u, n)| (a.player_slot_id, u, n as usize)));
    }
    let kinds: HashSet<(u32, u32)> = kinds(replay, &places, &candidates[..ordered]).into_iter().collect();
    let likely: Vec<[bool; MAX_BATCH + 1]> = candidates[ordered..].iter().map(|c| {
        let place = &places[c.place];
        let trains = units[place.unit].trains.contains(&units[c.unit as usize].name);
        std::array::from_fn(|m| BATCHES.contains(&m) && (trains && kinds.contains(&(place.slot, c.unit)) || on_cards.contains(&(place.slot, c.unit, m))))
    }).collect();

    let mut found = Vec::new();
    // Shipments first: villagers of a shipment look like trained ones.
    let mut explained = shipments(replay, &frames, &maps, &places, &candidates, &mut found);
    // Units that come with a building.
    for s in &sites {
        let (Some(unit), Some(time)) = (s.gift, s.finished_ms) else { continue };
        explained.extend(frames.list.iter().position(|f| f.0 == time));
        if !contested_at(replay, &places, s.slot, s.x, s.z, time) {
            let building_id = places.iter().find(|p| is_site(s, p)).and_then(|p| p.id);
            found.push((s.slot, Production { time_ms: time, unit: units[unit].name.clone(), count: 1, source: "free", building_id, card: None }));
        }
    }
    let sums: Vec<Option<Vec<Option<u32>>>> = candidates.iter().map(|c| places[c.place].height.map(|h| c.sums(&places[c.place], h))).collect();
    let mut left = TRAINED_WORK;
    let mut left_for_unordered = TRAINED_WORK;
    // Proofs of units without an order, and in how many ways each could have come about.
    let mut unordered: Vec<(usize, u32, usize, usize)> = Vec::new();
    let mut left_for_many = MANY_WORK;
    // Frames that units from known buildings do not explain, and those they do.
    let mut open = Vec::new();
    // (Candidate, number, frame).
    let mut trained: Vec<(usize, usize, usize)> = Vec::new();
    let mut proven = explained.clone();
    for &i in &frames.busy {
        let (time, sum, objects) = frames.list[i];
        if objects == 0 || !explained.insert(i) {
            continue;
        }
        // Checksum 16 tells if a single object was made.
        let most = if frames.single_object(i).is_some() { 1 } else { MAX_BATCH };
        let active: Vec<(usize, &Vec<Option<u32>>)> = candidates[..ordered].iter().enumerate().filter(|(_, c)| !c.card && c.active(time)).filter_map(|(c, _)| Some((c, sums[c].as_ref()?))).collect();
        let starts = frames.starts(i);
        if !spend(&mut left, (starts.len() * 2 + active.len()) * BATCHES.len()) {
            break;
        }
        let ways = starts.len() * active.len();
        if ways * BATCHES.len() > MAX_WAYS {
            continue;
        }
        let targets: Vec<Targets> = (0..=MAX_BATCH).map(|m| Targets::new(&maps.past[m], if BATCHES.contains(&m) || active.iter().any(|a| a.1[m].is_some()) { &starts } else { &[] }, sum)).collect();
        // Each hit is one way to explain the frame: one or two groups of (candidate, number).
        let mut hits: Vec<Vec<(usize, usize)>> = Vec::new();
        for &(c, s) in &active {
            hits.extend((1..=most).filter(|&m| s[m].is_some_and(|s| targets[m].contains(s))).map(|m| vec![(c, m)]));
        }
        let by_order = !hits.is_empty();
        if hits.is_empty() && spend(&mut left_for_unordered, (candidates.len() - ordered) * 6) {
            for c in (ordered..candidates.len()).filter(|&c| places[candidates[c].place].since < time) {
                let Some(s) = &sums[c] else { continue };
                hits.extend(BATCHES.into_iter().filter(|&m| m <= most && s[m].is_some_and(|s| targets[m].contains(s))).map(|m| vec![(c, m)]));
            }
        }
        let by_order = by_order || hits.is_empty();
        if hits.is_empty() && most > 1 {
            hits = one_click(&maps, &places, &candidates, &active, &starts, sum, time, &mut left_for_many);
        }
        // A building that was built again in the same place is the same to the checksum: the newer one it is.
        let meaning = |hit: &[(usize, usize)]| -> Vec<(u32, u32, usize)> {
            hit.iter().map(|&(c, m)| (places[candidates[c].place].slot, candidates[c].unit, m)).collect()
        };
        let Some(hit) = hits.iter().max_by_key(|h| h.iter().map(|g| places[candidates[g.0].place].since).max()) else {
            open.push(i);
            continue;
        };
        proven.insert(i);
        if hits.iter().any(|h| meaning(h) != meaning(hit)) {
            continue;
        }
        if !by_order {
            let (c, m) = hit[0];
            let is_likely = likely[c - ordered][m];
            let tried: usize = (ordered..candidates.len()).filter(|&c| places[candidates[c].place].since < time)
                .map(|c| (1..=most).filter(|&m| BATCHES.contains(&m) && (!is_likely || likely[c - ordered][m])).count()).sum();
            // One that the player never ordered must be seen twice.
            let ways = if kinds.contains(&(places[candidates[c].place].slot, candidates[c].unit)) { starts.len() * tried } else { usize::MAX };
            unordered.push((c, time, m, ways));
            continue;
        }
        trained.extend(hit.iter().map(|&(c, m)| (c, m, i)));
    }
    let shooters = shooters(units, &frames, &replay.shots, &places, &candidates, &trained);
    for &(c, m, i) in trained.iter().filter(|t| !shooters.contains(&candidates[t.0].place)) {
        let (place, time) = (&places[candidates[c].place], frames.list[i].0);
        if !contested(replay, &places, place, time) {
            found.extend(candidates[c].made(m).into_iter().map(|(u, count)| {
                (place.slot, Production { time_ms: time, unit: units[u as usize].name.clone(), count, source: "trained", building_id: place.id, card: None })
            }));
        }
    }
    // Other units count only at a height that units with an order confirm.
    let confirmed: HashSet<usize> = trained.iter().map(|t| candidates[t.0].place).filter(|p| !shooters.contains(p)).collect();
    let is_sure = |p: usize| !places[p].found || confirmed.contains(&p);
    for &(c, time, m, ways) in unordered.iter().filter(|u| is_sure(candidates[u.0].place)) {
        let place = &places[candidates[c].place];
        let again = unordered.iter().any(|o| o.1 != time && candidates[o.0].unit == candidates[c].unit && places[candidates[o.0].place].building == place.building);
        if (ways <= MAX_WAYS_FOR_OTHERS || again) && !contested(replay, &places, place, time) {
            found.push((place.slot, Production { time_ms: time, unit: units[candidates[c].unit as usize].name.clone(), count: m as u32, source: "free", building_id: place.id, card: None }));
        }
    }
    beside_others(&frames, &maps, &candidates[..ordered], &sums, &proven, &open, |c, m, time| {
        let place = &places[candidates[c].place];
        if is_sure(candidates[c].place) && !contested(replay, &places, place, time) {
            found.extend(candidates[c].made(m).into_iter().map(|(u, count)| {
                (place.slot, Production { time_ms: time, unit: units[u as usize].name.clone(), count, source: "trained", building_id: place.id, card: None })
            }));
        }
    });
    found.sort_by_key(|f| f.1.time_ms);
    correct_sources(replay, &places, &mut found);
    // A building that made something was finished before.
    let mut sites = sites;
    for s in sites.iter_mut() {
        let Some(id) = s.id else { continue };
        let first = found.iter().find(|f| f.0 == s.slot && f.1.building_id == Some(id) && f.1.source == "trained").map(|f| f.1.time_ms);
        if first.is_some_and(|t| s.finished_ms.or(s.begun_ms).is_some_and(|f| t <= f)) {
            (s.begun_ms, s.finished_ms) = (None, None);
        }
    }
    (found, sites)
}

/// The checksum of a frame does not say why a unit was made. Units of a card or a technology come in the very frame in which
/// it is completed, and Italians get a villager with each technology: these are not from an order, even if there was one.
fn correct_sources(replay: &ReplayData, places: &[Place], found: &mut [(u32, Production)]) {
    /// A technology without a proven end is done this close to its usual time.
    const SLACK_MS: u32 = 60;
    let known: HashSet<u32> = places.iter().filter_map(|p| p.id).collect();
    let mut done: HashMap<(u32, u32), Vec<&GameAction>> = HashMap::new();
    for a in replay.actions.iter().filter(|a| brings_units(a).is_some()) {
        if let Some(ms) = number(a, "done_ms") {
            done.entry((a.player_slot_id, ms as u32)).or_default().push(a);
        }
    }
    let brings = |a: &GameAction, unit: &str| brings_units(a).is_some_and(|name| replay.files.card_units(name).iter().any(|u| u.0 == unit));
    let civ = |slot: u32| replay.players.iter().find(|p| p.slot_id == slot).map_or("", |p| p.civ_name.as_str());
    // Last villager of each Town Center that was trained.
    let mut last: HashMap<Option<u32>, u32> = HashMap::new();
    for (slot, p) in found.iter_mut().filter(|f| f.1.source != "shipment") {
        let (slot, time) = (*slot, p.time_ms);
        let now = done.get(&(slot, time)).map_or(&[][..], |d| d);
        let card = now.iter().copied().find(|a| a.command_id == 2 && brings(a, &p.unit)).or_else(|| replay.actions.iter().find(|a| {
            p.source == "free" && a.command_id == 2 && a.player_slot_id == slot && number(a, "done_ms").is_none()
                && time.saturating_sub(a.time).abs_diff(SHIPMENT_MS) <= 130 && brings(a, &p.unit)
        }));
        if let Some(name) = card.and_then(brings_units) {
            (p.source, p.card) = ("shipment", Some(name.to_string()));
            continue;
        }
        let Some(unit) = replay.files.units.iter().find(|u| u.name == p.unit) else { continue };
        if now.iter().any(|a| brings(a, &p.unit) || (a.command_id == 2 && BONUS.contains(&(civ(slot), p.unit.as_str())))) {
            p.source = "free";
        } else if p.source == "free" && p.building_id.is_none() {
            // Ordered in a building whose id is not known.
            let made_there = places.iter().filter(|q| q.slot == slot && q.id.is_none()).any(|q| {
                let building = &replay.files.units[q.unit];
                building.name == "TradingPost" || building.trains.contains(&p.unit)
            });
            let ordered = || replay.actions.iter().any(|a| a.command_id == 2 && a.player_slot_id == slot && a.time < time && time - a.time < ORDER_LASTS_MS
                && a.details.get("proto_name").and_then(|v| v.as_str()) == Some(p.unit.as_str()) && !a.selected_ids.iter().any(|id| known.contains(id)));
            if made_there && ordered() {
                p.source = "trained";
            }
        } else if p.source == "trained" && p.count == 1 && civ(slot) == "Italians" && p.unit == "Settler" {
            let train = (unit.train_seconds * 1000.0) as u32;
            let mut own = replay.actions.iter().filter(|a| a.player_slot_id == slot && a.time < time);
            let follows = |from: u32| time.saturating_sub(from).abs_diff(train) <= 150;
            let queued = last.get(&p.building_id).is_some_and(|&t| follows(t))
                || own.clone().any(|a| a.command_id == 2 && follows(a.time) && a.selected_ids.iter().any(|id| Some(*id) == p.building_id));
            let from_technology = own.any(|a| a.command_id == 1 && number(a, "research_ms").is_some_and(|ms| ms > 0.0 && (time - a.time).abs_diff(ms as u32) <= SLACK_MS));
            p.source = match (queued, from_technology) {
                (true, false) => "trained",
                (false, true) => "free",
                _ => "unclear",
            };
            if p.source == "trained" {
                last.insert(p.building_id, time);
            }
        }
    }
}

/// Places whose height comes from one who stood still and shot, not from units: one at a time, mostly with shots
/// in the air, and faster than units can be trained.
fn shooters(units: &[UnitData], frames: &Frames, in_air: &[bool], places: &[Place], candidates: &[Candidate], trained: &[(usize, usize, usize)]) -> HashSet<usize> {
    (0..places.len()).filter(|&p| {
        let own: Vec<_> = trained.iter().filter(|t| candidates[t.0].place == p).collect();
        let alone = |t: &(usize, usize, usize)| t.1 == 1 && in_air.get(t.2) == Some(&true) && trained.iter().filter(|o| o.2 == t.2).count() == 1;
        let fast = own.windows(2).filter(|w| w[0].0 == w[1].0 && alone(w[0]) && alone(w[1]) && frames.list[w[1].2].0 - frames.list[w[0].2].0 < candidates[w[0].0].soonest).count();
        // Units ordered one after the other come exactly this far apart.
        let regular = own.windows(2).any(|w| {
            let train = (units[candidates[w[0].0].unit as usize].train_seconds * 1000.0) as u32;
            w[0].0 == w[1].0 && (frames.list[w[1].2].0 - frames.list[w[0].2].0).abs_diff(train) < 150
        });
        places[p].found && !own.is_empty() && (!regular && own.iter().all(|t| alone(t)) || (fast > 0 && 2 * fast + 1 >= own.len()))
    }).collect()
}

/// Finds units in frames in which one other object was made as well, such as a shot. What it adds is
/// not known, but one who stands still and shoots again and again adds the same each time. So the
/// value is taken from frames in which it was the only object, if two of them agree.
fn beside_others(frames: &Frames, maps: &Maps, candidates: &[Candidate], sums: &[Option<Vec<Option<u32>>>], proven: &HashSet<usize>, open: &[usize], mut found: impl FnMut(usize, usize, u32)) {
    // Times of the last event of each object: a shot is gone soon.
    let mut gone: Vec<(u32, u32)> = (0..frames.list.len()).filter_map(|i| Some((frames.list[i].0, frames.single_object(i)?))).collect();
    gone.dedup();
    let mut left = OTHERS_WORK;
    let mut values: Vec<(u32, u32)> = Vec::new();
    for &i in frames.shots.iter().chain(frames.busy.iter().filter(|i| !proven.contains(i) && frames.single_object(**i).is_some())) {
        let starts = frames.starts(i);
        if starts.len() > 200 || !spend(&mut left, starts.len() * 10) {
            continue;
        }
        values.extend(starts.iter().map(|&s| (apply(&maps.past[1], s) ^ frames.list[i].1, frames.list[i].0)));
    }
    values.sort_unstable();
    values.dedup();
    // (time, value) of each that another frame shares.
    let mut known: Vec<(u32, u32)> = values.chunk_by(|a, b| a.0 == b.0).filter(|g| g.len() > 1).flatten().map(|&(v, t)| (t, v)).collect();
    known.sort_unstable();
    for &i in open {
        let (time, sum, objects) = frames.list[i];
        if objects == 0 || frames.single_object(i).is_some() {
            continue;
        }
        let near = &known[known.partition_point(|k| k.0 + OTHERS_NEAR_MS < time)..known.partition_point(|k| k.0 <= time + OTHERS_NEAR_MS)];
        let mut near: Vec<u32> = near.iter().map(|k| k.1).collect();
        near.sort_unstable();
        near.dedup();
        let active: Vec<(usize, &Vec<Option<u32>>)> = candidates.iter().enumerate().filter(|(_, c)| !c.card && c.active(time)).filter_map(|(c, _)| Some((c, sums[c].as_ref()?))).collect();
        if near.is_empty() || active.is_empty() {
            continue;
        }
        let starts = frames.starts(i);
        let ways = starts.len() * active.len() * near.len() * 2;
        if ways > MAX_WAYS_CHECKED || !spend(&mut left, starts.len() * 6 + active.len() * near.len() * 12) {
            continue;
        }
        let mut hits: Vec<(usize, usize)> = Vec::new();
        for m in 1..=MAX_BATCH {
            if active.iter().all(|a| a.1[m].is_none()) {
                continue;
            }
            let targets = Targets::new(&maps.past[m + 1], &starts, sum);
            for &v in &near {
                let first = apply(&maps.past[m], v);
                for (c, s) in active.iter().filter_map(|&(c, s)| Some((c, s[m]?))) {
                    if targets.contains(first ^ s) || targets.contains(apply(&maps.past[1], s) ^ v) {
                        hits.push((c, m));
                    }
                }
            }
        }
        hits.dedup();
        if let [(c, m)] = hits[..] {
            let k = gone.partition_point(|g| g.0 <= time);
            let shots: Vec<u32> = gone[k..].iter().take_while(|g| g.0 < time + 3000).map(|g| g.1).collect();
            let ok = ways <= MAX_WAYS_BESIDE || m == 1 && shots.iter().any(|&p| {
                let id = |v: u32| v & 0x3FFFF < 8000 && v >> 18 < 500;
                let last = back(back(objects) ^ p) ^ LABEL;
                id(back(objects) ^ add(object_event(p), LABEL)) || id(back(last) ^ add(0, LABEL))
            });
            if ok { found(c, m, time); }
        }
    }
}

/// Cards with more kinds of units bring one or all of them.
const MAX_PAIRED: usize = 4;

/// The units that a card may bring: (unit, number).
fn loads(replay: &ReplayData, card: &str) -> Vec<Vec<(u32, u32)>> {
    let groups: Vec<(u32, u32)> = replay.files.card_units(card).iter()
        .filter_map(|(unit, n)| Some((replay.files.units.iter().position(|u| u.name == *unit)? as u32, *n))).collect();
    // Some cards list all their units, others several of which a part comes: mostly one or two, in any order.
    let mut loads: Vec<Vec<(u32, u32)>> = groups.iter().map(|&g| vec![g]).collect();
    if groups.len() <= MAX_PAIRED {
        loads.extend(groups.iter().enumerate().flat_map(|(i, &g)| groups.iter().enumerate().filter(move |(j, h)| *j != i && h.0 != g.0).map(move |(_, &h)| vec![g, h])));
    }
    loads.push(groups);
    loads.sort_unstable();
    loads.dedup();
    loads.retain(|l| (1..=MAX_UNITS as u64).contains(&l.iter().map(|g| g.1 as u64).sum()));
    loads
}

/// Units that a civ gets with each shipment, beside those of the card. Any others found that way were chance.
const BONUS: [(&str, &str); 4] = [("Germans", "Uhlan"), ("Inca", "deChasqui"), ("Indians", "ypSettlerIndian"), ("Indians", "ypConsulateGardener")];

/// Looks for the units of every shipment at the buildings of the player. Returns the frames that one explains.
fn shipments(replay: &ReplayData, frames: &Frames, maps: &Maps, places: &[Place], candidates: &[Candidate], found: &mut Vec<(u32, Production)>) -> HashSet<usize> {
    let units = &replay.files.units;
    let mut explained = HashSet::new();
    let mut left = SHIPMENT_WORK;
    let bonus: Vec<(u32, u32)> = replay.players.iter().flat_map(|p| BONUS.iter().filter(move |b| b.0 == p.civ_name).filter_map(move |b| Some((p.slot_id, units.iter().position(|u| u.name == b.1)? as u32)))).collect();
    // Those with a proven time first; the others cannot arrive at the same moment.
    let done = |a: &GameAction| number(a, "done_ms").map(|ms| ms as u32);
    let arrivals: HashSet<(u32, u32)> = replay.actions.iter().filter(|a| a.command_id == 2).filter_map(|a| Some((a.player_slot_id, done(a)?))).collect();
    // Technologies bring units in the same way, if the time is proven.
    let (first, last): (Vec<&GameAction>, Vec<&GameAction>) = replay.actions.iter()
        .filter(|a| a.command_id == 2 || (a.command_id == 1 && done(a).is_some())).partition(|a| done(a).is_some());
    for a in first.into_iter().chain(last) {
        let Some(card) = brings_units(a) else { continue };
        let shipment = a.command_id == 2;
        let loads = loads(replay, card);
        let done = done(a);
        let (from, to) = match done {
            // The units come in the same frame, without exception.
            Some(ms) => (ms, ms),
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
            let (time, sum, objects) = frames.list[i];
            if sums.is_empty() || objects == 0 || explained.contains(&i) || (done.is_none() && arrivals.contains(&(a.player_slot_id, time))) {
                continue;
            }
            let starts = frames.starts(i);
            if !spend(&mut left, starts.len() * sums.len()) {
                return explained;
            }
            let alone = frames.single_object(i).is_some();
            let hit = sums.iter().filter(|s| places[s.0].since < time && (s.1 == 1 || !alone))
                .find(|&&(_, m, units, _)| starts.iter().any(|&s| apply(&maps.past[m], s) == sum ^ units));
            let mut hit = hit.map(|&(p, _, _, load)| (p, load.clone()));
            // Some civs get units of another kind with each shipment.
            let on_time = done.is_some() || time.saturating_sub(a.time).abs_diff(SHIPMENT_MS) <= 130;
            if hit.is_none() && shipment && on_time && !alone && !bonus.is_empty() && spend(&mut left, starts.len() * MAX_UNITS + sums.len() * bonus.len() * 2 * MAX_TOGETHER) {
                let targets: Vec<Targets> = maps.past.iter().map(|past| Targets::new(past, &starts, sum)).collect();
                hit = sums.iter().filter(|s| places[s.0].since < time).find_map(|&(p, m, units, load)| {
                    let (place, height) = (&places[p], places[p].height?);
                    bonus.iter().filter(|k| k.0 == a.player_slot_id && load.iter().all(|l| l.0 != k.1)).find_map(|&(_, u)| {
                        let mut more = 0;
                        (1..=MAX_TOGETHER.min(MAX_UNITS.saturating_sub(m))).find_map(|n| {
                            more = add_unit(more, u, place.x.to_bits(), height, place.z.to_bits());
                            let fits = targets[m + n].contains(apply(&maps.past[n], units) ^ more) || targets[m + n].contains(apply(&maps.past[m], more) ^ units);
                            fits.then(|| (p, load.iter().copied().chain([(u, n as u32)]).collect::<Vec<_>>()))
                        })
                    })
                });
            }
            let Some((p, load)) = hit else { continue };
            // The same units may have been trained there. Without a proven time, only the usual 40 s tell a shipment.
            let trained = load.iter().all(|&(u, _)| candidates.iter().any(|c| !c.card && c.place == p && c.unit == u && c.active(time)));
            if done.is_none() && trained && (time - a.time).abs_diff(40_020) > 130 {
                continue;
            }
            explained.insert(i);
            if !contested(replay, places, &places[p], time) {
                found.extend(load.iter().map(|&(u, n)| (a.player_slot_id, Production {
                    time_ms: time, unit: units[u as usize].name.clone(), count: n, source: if shipment { "shipment" } else { "free" }, building_id: places[p].id,
                    card: shipment.then(|| card.to_string()),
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

    fn find(r: &ReplayData) -> Vec<(u32, Production)> {
        Frames::new(&r.world_checksums, &r.shots).map_or(Vec::new(), |f| super::find(r, f))
    }
    use crate::types::{Player, StartObject};

    const CENTER: [f32; 3] = [100.25, 3.1, 60.5];
    const BARRACKS: [f32; 2] = [140.75, 80.125];

    /// Frames of 45 and 55 ms. `made` has, by frame, the units made: (type, x, y, z).
    fn record(frames: usize, made: &[(usize, Vec<(u32, [f32; 3])>)]) -> Vec<(u32, u32, u32)> {
        let mut state = 12_345;
        let time = |i: usize| (i * 50 + i % 2 * 5) as u32;
        (0..frames).map(|i| {
            (0..1 + i % 4).for_each(|_| state = draw(state));
            // The length of the frame before, not of this one.
            let last = time(i.saturating_sub(1));
            let sum = add(add(add(0, last - time(i.saturating_sub(2))), state >> 16), last + 100);
            let units = made.iter().filter(|m| m.0 == i).flat_map(|m| &m.1);
            let sum = units.fold(sum, |s, (u, p)| add_unit(s, *u, p[0].to_bits(), p[1].to_bits(), p[2].to_bits()));
            // Checksum 16 of several objects.
            (time(i), sum, if made.iter().any(|m| m.0 == i) { 12_345 } else { 0 })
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
            name: name.into(), train_seconds: seconds, moves, radius: [4.0, 4.0], trains: trains.iter().map(|t| t.to_string()).collect(), ..Default::default()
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
        // The first cannot be from the order.
        let made = find(&r).into_iter().map(|f| (f.1.time_ms, f.1.count, f.1.source)).collect::<Vec<_>>();
        assert_eq!(made, [(5_000, 1, "free"), (35_000, 5, "trained")]);
        r.world_checksums[700].1 ^= 1;
        assert_eq!(list(&r).len(), 1);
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
    fn a_building_can_move() {
        let mut r = barracks();
        let at = |height| [BARRACKS[0], height, BARRACKS[1]];
        let (before, after) = (at(3.194_321), at(3.171_234));
        r.world_checksums = record(4_000, &[
            (900, vec![(3, before); 5]), (1_500, vec![(3, before); 2]), (2_100, vec![(3, before)]), (2_800, vec![(3, after); 5]), (3_600, vec![(3, after); 3]),
        ]);
        assert_eq!(list(&r).iter().map(|f| (f.1, f.3)).collect::<Vec<_>>(), [(45_000, 5), (75_000, 2), (105_000, 1), (140_000, 5), (180_000, 3)]);
    }

    #[test]
    fn nothing_is_trained_every_three_seconds() {
        let mut r = barracks();
        let at = [BARRACKS[0], 3.194_321, BARRACKS[1]];
        r.world_checksums = record(4_000, &[(900, vec![(3, at)]), (960, vec![(3, at)]), (1_020, vec![(3, at)])]);
        assert_eq!(list(&r), []);
    }

    #[test]
    fn units_without_an_order_need_two_frames() {
        let mut r = game();
        r.actions = vec![order(5_000, 1, 99, 3)];
        r.world_checksums = record(3_000, &[(700, vec![(1, CENTER)]), (1_700, vec![(1, CENTER)])]);
        r.world_checksums[700].2 = object_event(0x40010);
        // Checksum 16 says that nothing was made here.
        r.world_checksums[1_700].2 = 0;
        assert_eq!(list(&r), []);
        r.world_checksums[1_700].2 = object_event(0x40011);
        assert_eq!(list(&r).iter().map(|f| (f.1, f.3)).collect::<Vec<_>>(), [(35_000, 1), (85_000, 1)]);
    }

    #[test]
    fn a_unit_beside_a_shot_is_found() {
        let mut r = game();
        r.actions = vec![order(5_000, 1, 7, 1)];
        let shot = (3, [40.5, 7.25, 90.125]);
        r.world_checksums = record(2_000, &[(640, vec![shot]), (700, vec![shot, (1, CENTER)]), (760, vec![shot])]);
        // The object checksums: one shot, a shot and a unit, one shot. Each shot is gone after 300 ms.
        for (i, id) in [(640, 0x80020), (646, 0x80020), (760, 0x80021), (766, 0x80021)] {
            r.world_checksums[i].2 = object_event(id);
        }
        r.world_checksums[700].2 = 12_345;
        r.shots = (0..2_000).map(|i| [640, 700, 760].contains(&i)).collect();
        assert_eq!(list(&r), [(1, 35_000, "Farmer".into(), 1, Some(7))]);
        // Seen only once alone, it is not known to be a shot that repeats.
        r.world_checksums[760] = r.world_checksums[640];
        assert_eq!(list(&r), []);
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
    fn units_of_three_buildings_in_one_frame_are_found() {
        let mut r = game();
        let places = [[100.25, 60.5], [140.75, 80.125], [40.5, 90.25]];
        r.starting_state.objects = (0..3).map(|i| StartObject { id: 7 + i, owner: 1, position: [places[i as usize][0], 3.1, places[i as usize][1]], ..Default::default() }).collect();
        r.actions = (0..3).map(|i| order(5_000, 1, 7 + i, 1)).collect();
        let at = |i: usize| (1, [places[i][0], 3.1, places[i][1]]);
        r.world_checksums = record(2_000, &[(700, vec![at(0), at(0), at(1), at(1), at(2), at(2)])]);
        assert_eq!(list(&r).iter().map(|f| (f.1, f.3, f.4)).collect::<Vec<_>>(), [(35_000, 2, Some(7)), (35_000, 2, Some(8)), (35_000, 2, Some(9))]);
        // Not in the order in which they were built.
        r.world_checksums = record(2_000, &[(700, vec![at(2), at(2), at(1), at(1), at(0), at(0)])]);
        assert_eq!(list(&r), []);
    }

    #[test]
    fn an_army_is_made_of_its_units() {
        let mut r = game();
        r.files.armies.insert("Farmer".into(), vec![("Guard".into(), 2), ("Barracks".into(), 1)]);
        r.actions = vec![order(5_000, 1, 7, 1)];
        r.world_checksums = record(2_000, &[(700, vec![(3, CENTER), (3, CENTER), (2, CENTER)])]);
        assert_eq!(list(&r).iter().map(|f| (f.1, &f.2[..], f.3)).collect::<Vec<_>>(), [(35_000, "Guard", 2), (35_000, "Barracks", 1)]);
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
