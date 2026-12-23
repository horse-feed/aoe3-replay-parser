//! Follows the ground under buildings from the desync checksums.
//!
//! When the first villager starts to build, the game levels the ground, and once more when the building is finished.
//! Checksum 6 has each corner of the terrain it touches, with the new height. Everything that goes into the new heights
//! is known, so both moments can be found and the height at which the building stands is exact.

use crate::checksum::add;
use crate::types::{GameAction, ReplayData};
use crate::unit_checksum::{apply, back, linear, Frames, Map};
use std::cell::RefCell;
use std::collections::HashMap;

/// How far from a building the ground is changed.
const REACH: f32 = 6.0;
/// The ground is moved during this share of the construction.
const LEVELED_AT: f32 = 0.001;
/// Constructions nearby that may have been missed.
const MAX_UNSEEN: usize = 4;
/// A frame that can be explained in more ways is not looked at for two things at once.
const MAX_WAYS: usize = 1 << 15;
const ORDER_LASTS_MS: u32 = 600_000;
/// How many units of one kind come out of a building at once.
const BATCHES: [usize; 6] = [1, 2, 3, 4, 5, 10];
/// The first of `RATES` are the most common.
const COMMON_RATES: usize = 5;
/// Frames at the start of a construction that may be missed.
const MAX_MISSED: usize = 3;
/// Lengths of frames to keep for each construction.
const MAX_LENGTHS: usize = 200;
const MAX_SITES: usize = 400;
/// The most work, in steps of about a nanosecond.
const WORK: u64 = 500_000_000;
/// A finished building of the first kind comes with a unit of the second.
const GIFTS: [(&str, &str); 2] = [("Manor", "Settler"), ("deTorp", "deTorpBush")];
/// Nothing is built faster than by so many villagers. Of 21,000 buildings, the fastest took a twelfth of the time of one
/// villager; matches 30 to 1200 ms after the start are the ground being leveled again.
const FASTEST: f32 = 20.0;
/// A building placed so close to another took its place.
const SAME_PLACE: f32 = 1.0;
/// How fast builders work compared to a villager: explorers, Coureurs, all kinds of wagons and so on.
const RATES: [f32; 25] = [1.0, 0.3, 2.0, 1.2, 3.0, 1.33, 0.5, 4.0, 2.66, 0.36, 1.5, 0.6, 5.0, 0.75, 6.0, 1.25, 1.1, 2.5, 0.12, 0.4, 0.52, 0.125, 0.225, 0.45, 1.3];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Placed,
    /// Share built, times what a villager does in a second.
    Rising { built: f32, rate: Rate },
    Leveled,
    Finished,
    /// Deleted, or another building was placed where it stood.
    Gone,
}

#[derive(Debug, Clone)]
pub struct Site {
    /// Position of the order among the actions, if it was not there from the start.
    pub action: Option<usize>,
    pub slot: u32,
    pub id: Option<u32>,
    pub unit: usize,
    pub x: f32,
    pub z: f32,
    /// What a villager needs to build it, in seconds.
    points: f32,
    /// The same for an Italian architect, who builds without wood.
    free_points: Option<f32>,
    pub placed_ms: u32,
    pub begun_ms: Option<u32>,
    pub finished_ms: Option<u32>,
    /// The height it got when it was finished, if that was seen.
    pub height: Option<f32>,
    pub stage: Stage,
    /// Corners under it, and those around with the share of their height that they keep.
    under: Vec<usize>,
    around: Vec<(usize, f32)>,
    /// Heights of the corners under it before, and their mean.
    /// The unit that came with it.
    pub gift: Option<usize>,
    /// On flat ground the start looks like the end: whether it was the start is only known once the end is seen.
    either: bool,
    /// Heights it may stand at, each with the time since when.
    pub heights: Vec<(u32, f32)>,
    /// Heights it may stand at if something nearby was built without being seen.
    pub unsure: Vec<f32>,
    /// What the ground may be like, as long as nothing changes nearby.
    guesses: Option<Vec<Guess>>,
}

/// Constructions nearby that were not seen, as (site, how often it leveled the ground), and what this one then does.
#[derive(Debug, Clone)]
struct Guess {
    unseen: Vec<(usize, u8)>,
    /// Leveling the ground.
    level: Event,
    /// The same after the unit that comes with the building.
    with_gift: Vec<Event>,
    /// What the first frames may be, by their lengths.
    starts: RefCell<HashMap<Vec<u32>, Vec<(Rate, Event)>>>,
    before: Vec<f32>,
    mean: f32,
}

/// The outline of a building.
struct Rect {
    x: f32,
    z: f32,
    r: [f32; 2],
    facing: [f32; 2],
}

impl Rect {
    fn is_straight(&self) -> bool {
        self.facing[0].abs() < 0.001 || self.facing[1].abs() < 0.001
    }

    /// Half its size along the axes of the map.
    fn extent(&self) -> [f32; 2] {
        let [fx, fz] = self.facing.map(f32::abs);
        let [rx, rz] = self.r;
        if fx < 0.001 { [rx, rz] } else if fz < 0.001 { [rz, rx] } else { [fz * rx + fx * rz, fx * rx + fz * rz] }
    }

    /// A point as seen from the building: to its side and to its front.
    fn seen(&self, x: f32, z: f32) -> [f32; 2] {
        let ([fx, fz], dx, dz) = (self.facing, x - self.x, z - self.z);
        [dx * fz - dz * fx, dx * fx + dz * fz]
    }

    fn touches(&self, [x, z]: [f32; 2], tile: f32) -> bool {
        if self.is_straight() {
            return true;
        }
        let corners = [(x, z), (x + tile, z), (x, z + tile), (x + tile, z + tile)].map(|(x, z)| self.seen(x, z));
        (0..2).all(|k| corners.iter().any(|c| c[k] <= self.r[k]) && corners.iter().any(|c| c[k] >= -self.r[k]))
    }

    /// Computed as the game does, for the same rounding.
    fn distance(&self, x: f32, z: f32) -> f32 {
        let [side, front] = self.seen(x, z);
        if side.abs() <= self.r[0] && front.abs() <= self.r[1] {
            return 0.0;
        }
        let ([fx, fz], [r, f]) = (self.facing, self.r);
        let corners = [(-r, -f), (-r, f), (r, f), (r, -f)].map(|(r, f)| (self.x + fx * f + fz * r, self.z + fz * f + -fx * r));
        let mut least = f32::MAX;
        for k in 0..4 {
            let ((ax, az), (bx, bz)) = (corners[k], corners[(k + 1) % 4]);
            let (ex, ez) = (bx - ax, bz - az);
            let along = (((x - ax) * ex + (z - az) * ez) / (ex * ex + ez * ez)).clamp(0.0, 1.0);
            let (dx, dz) = (x - (ax + ex * along), z - (az + ez * along));
            least = least.min((dx * dx + dz * dz).sqrt());
        }
        least
    }
}

pub struct Ground {
    heights: Vec<f32>,
    nx: usize,
    nz: usize,
    tile: f32,
    maps: HashMap<usize, Box<Map>>,
}

/// Number of values that something adds to the checksum, and what they are if it was 0 before.
type Event = (usize, u32);

/// Corners that change, as (number, new height).
type Change = Vec<(usize, f32)>;

impl Ground {
    pub fn new(replay: &ReplayData) -> Option<Self> {
        let t = &replay.starting_state.terrain;
        let (nx, nz, tile) = ((t.tiles_x as usize).saturating_add(1), (t.tiles_z as usize).saturating_add(1), t.tile_size as f32);
        (!t.exact_heights.is_empty() && nx.checked_mul(nz) == Some(t.exact_heights.len()) && nx > 1 && nz > 1 && tile > 0.0)
            .then(|| Ground { heights: t.exact_heights.clone(), nx, nz, tile, maps: HashMap::new() })
    }

    /// The corners of all tiles that a building touches, by x and then z.
    fn under(&self, x: f32, z: f32, r: [f32; 2], facing: [f32; 2]) -> Vec<usize> {
        let place = Rect { x, z, r, facing };
        let [ex, ez] = place.extent();
        let tile = |v: f32, n: usize| ((v / self.tile).floor().max(0.0) as usize).min(n - 2);
        let (x0, x1) = (tile(x - ex, self.nx), tile(x + ex, self.nx));
        let (z0, z1) = (tile(z - ez, self.nz), tile(z + ez, self.nz));
        let mut corners = Vec::new();
        for i in x0..=x1 {
            for j in z0..=z1 {
                if place.touches([i as f32 * self.tile, j as f32 * self.tile], self.tile) {
                    let c = i * self.nz + j;
                    corners.extend([c, c + 1, c + self.nz, c + self.nz + 1]);
                }
            }
        }
        corners.sort_unstable();
        corners.dedup();
        corners
    }

    fn mean(&self, under: &[usize]) -> f32 {
        under.iter().fold(0.0f32, |sum, &c| sum + self.heights[c]) / under.len() as f32
    }

    /// The ground under the building gets its mean height, and that around it goes over into it smoothly.
    fn level(&self, s: &Site) -> Change {
        let mean = self.mean(&s.under);
        s.around.iter().map(|&(c, old)| (c, mean * (1.0 - old) + self.heights[c] * old)).collect()
    }

    /// The corners that a building changes, with the share of its height that each keeps.
    fn around(&self, x: f32, z: f32, r: [f32; 2], facing: [f32; 2]) -> Vec<(usize, f32)> {
        let place = Rect { x, z, r, facing };
        let [ex, ez] = place.extent().map(|e| e + REACH);
        let corner = |v: f32, n: usize| ((v / self.tile).max(0.0) as usize).min(n - 1);
        let mut list = Vec::new();
        for i in corner(x - ex, self.nx)..=corner(x + ex + self.tile, self.nx) {
            for j in corner(z - ez, self.nz)..=corner(z + ez + self.tile, self.nz) {
                let off = place.distance(i as f32 * self.tile, j as f32 * self.tile);
                if off < REACH {
                    let t = off / REACH;
                    list.push((i * self.nz + j, (t * t) * (3.0 - 2.0 * t)));
                }
            }
        }
        list
    }

    fn matches(&mut self, e: Event, sum: u32, starts: &[u32]) -> bool {
        starts.binary_search(&self.before(e, sum)).is_ok()
    }

    /// The checksum before an event.
    fn before(&mut self, (values, own): Event, sum: u32) -> u32 {
        apply(self.maps.entry(values).or_insert_with(|| linear(|v| (0..values).fold(v, |s, _| back(s)))), sum ^ own)
    }

    /// Height of the ground at a point: each tile is two triangles.
    fn at(&self, x: f32, z: f32) -> f32 {
        let (x, z) = (x / self.tile, z / self.tile);
        let (i, j) = ((x as usize).min(self.nx - 2), (z as usize).min(self.nz - 2));
        let (u, v) = (x - i as f32, z - j as f32);
        let h = |i: usize, j: usize| self.heights[i * self.nz + j];
        let (a, b, c, d) = (h(i, j), h(i + 1, j), h(i, j + 1), h(i + 1, j + 1));
        if u > v { a + (b - a) * u + (d - b) * v } else { a + (c - a) * v + (d - c) * u }
    }

    /// The height it will stand at: the ground is leveled when the construction starts, and again when it ends.
    fn height_of(&self, s: &Site) -> f32 {
        let mean = self.mean(&s.under);
        match s.stage {
            Stage::Placed | Stage::Rising { .. } => s.under.iter().fold(0.0f32, |sum, _| sum + mean) / s.under.len() as f32,
            Stage::Leveled => mean,
            Stage::Finished | Stage::Gone => self.at(s.x, s.z),
        }
    }

    fn put(&mut self, change: &Change) {
        for &(c, h) in change {
            self.heights[c] = h;
        }
    }

    /// Calls `f` with the ground as it is after constructions that were not seen.
    fn after<T>(&mut self, sites: &[Site], unseen: &[(usize, u8)], f: impl FnOnce(&Self) -> T) -> T {
        let mut old: Vec<Change> = Vec::new();
        for &(j, times) in unseen {
            for _ in 0..times {
                let change = self.level(&sites[j]);
                old.push(change.iter().map(|&(c, _)| (c, self.heights[c])).collect());
                self.put(&change);
            }
        }
        let result = f(self);
        old.iter().rev().for_each(|change| self.put(change));
        result
    }

    /// The ground below a construction after its first frames, the last one first, and what is built by then.
    fn begin(&self, s: &Site, before: &[f32], lengths: &[f32], rate: Rate) -> Option<(Change, f32)> {
        let mut heights = before.to_vec();
        let mut built = 0.0;
        for (n, seconds) in lengths.iter().enumerate().rev() {
            let mean = heights.iter().fold(0.0f32, |sum, &h| sum + h) / heights.len() as f32;
            let now = built + seconds * rate.0 / rate.1;
            if now >= LEVELED_AT {
                let old = |c: usize| s.under.binary_search(&c).map_or(self.heights[c], |k| heights[k]);
                return (n == 0 && lengths.len() > 1).then(|| (s.around.iter().map(|&(c, t)| (c, mean * (1.0 - t) + old(c) * t)).collect(), now));
            }
            heights.iter_mut().for_each(|h| *h += (mean - *h) * ((now - built) / (LEVELED_AT - built)));
            built = now;
        }
        Some((s.under.iter().copied().zip(heights).collect(), built))
    }

    /// What may have happened nearby without being seen: nothing, or up to two constructions.
    fn unseen(sites: &[Site], k: usize) -> Vec<Vec<(usize, u8)>> {
        let mut single: Vec<(usize, u8)> = Vec::new();
        for (j, s) in sites.iter().enumerate().rev().filter(|(j, s)| *j != k && !matches!(s.stage, Stage::Finished | Stage::Gone) && s.overlaps(&sites[k])).take(MAX_UNSEEN) {
            single.push((j, 1));
            if s.stage != Stage::Leveled {
                single.push((j, 2));
            }
        }
        let mut all = vec![Vec::new()];
        all.extend(single.iter().map(|&s| vec![s]));
        for &b in &single {
            all.extend(single.iter().filter(|a| a.0 < b.0).map(|&a| vec![a, b]));
        }
        all
    }

    fn guesses(&mut self, sites: &[Site], k: usize, gift: Option<usize>) -> Vec<Guess> {
        let mut all = Self::unseen(sites, k);
        // Its own start may have been missed as well.
        if sites[k].stage == Stage::Placed {
            for n in 0..all.len() {
                let list = all[n].clone();
                all.push(list.iter().copied().chain([(k, 1)]).collect());
                if !list.is_empty() {
                    all.push([(k, 1)].into_iter().chain(list).collect());
                }
            }
        }
        all.into_iter().map(|unseen| {
            let s = &sites[k];
            let (level, before, mean, center) = self.after(sites, &unseen, |g| {
                (checksum(&g.level(s)), s.under.iter().map(|&c| g.heights[c]).collect(), g.mean(&s.under), g.at(s.x, s.z))
            });
            let is_last = s.stage == Stage::Leveled || unseen.iter().any(|u| u.0 == k);
            let with_gift = gift.filter(|_| is_last).map_or(Vec::new(), |u| [mean, center].map(|h| both(units_made(u as u32, 1, s.x, h, s.z), level)).to_vec());
            Guess { unseen, level, with_gift, starts: Default::default(), before, mean }
        }).collect()
    }

    /// Makes unseen constructions part of the ground.
    fn accept(&mut self, sites: &mut [Site], unseen: &[(usize, u8)], time: u32, changed: &mut Vec<usize>) {
        for &(j, times) in unseen {
            for _ in 0..times {
                let height = self.mean(&sites[j].under);
                let change = self.level(&sites[j]);
                self.put(&change);
                let s = &mut sites[j];
                s.stage = if s.stage == Stage::Placed { Stage::Leveled } else { Stage::Finished };
                if s.stage == Stage::Finished {
                    s.may_stand_at(time, height);
                }
            }
            changed.push(j);
        }
    }
}

fn checksum(change: &Change) -> Event {
    (2 * change.len(), change.iter().fold(0, |k, &(c, h)| add(add(k, c as u32), h.to_bits())))
}

/// Units that are made at one place.
fn units_made(unit: u32, n: usize, x: f32, height: f32, z: f32) -> Event {
    (5 * n, (0..n).fold(0, |s, _| [unit, x.to_bits(), height.to_bits(), z.to_bits(), 1].into_iter().fold(s, add)))
}

/// One after the other.
fn both(a: Event, b: Event) -> Event {
    (a.0 + b.0, (0..b.0).fold(a.1, |s, _| add(s, 0)) ^ b.1)
}

/// Work of a builder in a second, and the work it takes.
type Rate = (f32, f32);

impl Site {
    /// Rates at which it may be built.
    fn rates(&self) -> impl Iterator<Item = Rate> + '_ {
        RATES.iter().map(|&r| (r, self.points)).chain((1..=if self.points >= 100.0 { 300 } else { 0 }).map(|n| (1.0 + n as f32 / 1000.0, self.points))).chain(self.free_points.into_iter().flat_map(|p| [(1.0, p), (2.0, p), (1.65, p)]))
    }

    /// Whether both change the ground at the same corner.
    fn overlaps(&self, other: &Site) -> bool {
        let reach = |s: &Site| [s.around.first().map_or(0, |a| a.0), s.around.last().map_or(0, |a| a.0)];
        let ([a0, a1], [b0, b1]) = (reach(self), reach(other));
        a0 <= b1 && b0 <= a1 && self.around.iter().any(|a| other.around.binary_search_by_key(&a.0, |b| b.0).is_ok())
    }

    fn may_stand_at(&mut self, time: u32, height: f32) {
        if self.heights.last().map_or(true, |h| h.1.to_bits() != height.to_bits()) {
            self.heights.push((time, height));
        }
    }
}

/// Follows all constructions. The start of the recording must have the ground.
pub(crate) fn follow(replay: &ReplayData, frames: &Frames) -> Vec<Site> {
    let Some(mut ground) = Ground::new(replay) else { return Vec::new() };
    let units = &replay.files.units;
    let architects: Vec<u32> = replay.players.iter().filter(|p| p.civ_name == "Italians").map(|p| p.slot_id).collect();
    let site = |ground: &Ground, slot: u32, unit: usize, [x, z]: [f32; 2], facing: [f32; 2], placed_ms: u32| {
        let r = units[unit].radius;
        Site {
            id: None, action: None, slot, unit, x, z, points: units[unit].build_points, free_points: units[unit].free_build_points.filter(|&p| p > 0.0 && architects.contains(&slot)), placed_ms, begun_ms: None, finished_ms: None, height: None, stage: Stage::Placed,
            under: ground.under(x, z, r, facing), around: ground.around(x, z, r, facing), gift: None, either: false, heights: Vec::new(), unsure: Vec::new(), guesses: None,
        }
    };
    // Those of the start only for how the ground below them changes.
    let mut sites: Vec<Site> = replay.starting_state.objects.iter().filter(|o| o.owner > 0 && units.get(o.proto_id as usize).map_or(false, |u| !u.trains.is_empty() && !u.moves)).map(|o| {
        let [x, y, z] = o.position;
        Site { id: Some(o.id), height: Some(y), stage: Stage::Finished, heights: vec![(0, y)], ..site(&ground, o.owner, o.proto_id as usize, [x, z], [0.0, -1.0], 0) }
    }).collect();
    let mut orders = replay.actions.iter().enumerate().filter(|(_, a)| a.command_id == 3 && a.details.get("placed").and_then(|v| v.as_bool()) != Some(false)).peekable();
    let mut deletions = replay.actions.iter().filter(|a| a.command_id == 7).peekable();
    let makers = Makers::new(replay);
    let mut busy = frames.busy.iter().copied().peekable();
    let mut left = WORK;
    let mut changed: Vec<usize> = Vec::new();
    for i in 3..frames.list.len() {
        let (time, sum, _) = frames.list[i];
        while let Some(a) = deletions.next_if(|a| a.time < time) {
            for s in sites.iter_mut().filter(|s| s.slot == a.player_slot_id && s.placed_ms < a.time && s.id.is_some_and(|id| a.selected_ids.contains(&id))) {
                s.stage = Stage::Gone;
            }
        }
        while let Some((action, a)) = orders.next_if(|(_, a)| a.time < time) {
            let (Some([x, z]), Some(unit)) = (a.place, a.details.get("proto_id").and_then(|v| v.as_u64()).map(|p| p as usize)) else { continue };
            // Walls do not change the ground.
            if sites.len() >= MAX_SITES || !units.get(unit).map_or(false, |u| u.levels_ground && u.build_points > 0.0 && !u.name.contains("Wall")) || !(x > 0.0 && z > 0.0) {
                continue;
            }
            let [y, fx, _, fz] = a.height_and_facing.unwrap_or([f32::NAN, 0.0, 0.0, -1.0]);
            let k = sites.len();
            // It could not be placed if what stood there before was not gone.
            if a.details.get("placed").and_then(|v| v.as_bool()) == Some(true) {
                sites.iter_mut().filter(|s| (s.x - x).abs() < SAME_PLACE && (s.z - z).abs() < SAME_PLACE).for_each(|s| s.stage = Stage::Gone);
            }
            sites.push(Site { action: Some(action), id: a.details.get("building_id").and_then(|v| v.as_u64()).map(|v| v as u32), ..site(&ground, a.player_slot_id, unit, [x, z], [fx, fz], a.time) });
            // The order has the height of the ground there, which shows what happened nearby.
            if (y - ground.at(x, z)).abs() > 0.00001 {
                let seen = Ground::unseen(&sites, k).into_iter().find(|u| ground.after(&sites, u, |g| (g.at(x, z) - y).abs() < 0.000001));
                if let Some(unseen) = seen {
                    ground.accept(&mut sites, &unseen, time, &mut changed);
                }
            }
            let height = ground.height_of(&sites[k]);
            sites[k].may_stand_at(a.time, height);
            changed.push(k);
        }
        while busy.next_if(|&b| b < i).is_some() {}
        let is_busy = busy.peek() == Some(&i);
        let rising = sites.iter().any(|s| matches!(s.stage, Stage::Rising { .. }));
        // While nobody builds, nothing happens.
        if (is_busy || rising && !frames.is_quiet(i)) && !sites.is_empty() && left > 0 {
            let mut starts = frames.starts(i);
            starts.sort_unstable();
            // The frames before that may have been the first of a construction.
            let missed = (1..=MAX_MISSED).take_while(|&n| i >= n + 3 && !frames.is_quiet(i - n)).count();
            let times: Vec<u32> = (0..missed + 3).map(|n| frames.list[i - n].0).collect();
            step(replay, &mut ground, &mut sites, &mut changed, &makers, frames.single_object(i).is_some(), &times, sum, &starts, &mut left);
        }
        for k in std::mem::take(&mut changed) {
            for j in 0..sites.len() {
                if j == k || sites[j].overlaps(&sites[k]) {
                    sites[j].guesses = None;
                    let height = ground.height_of(&sites[j]);
                    sites[j].may_stand_at(time, height);
                    if sites[j].placed_ms > 0 || sites[j].stage != Stage::Finished {
                        for unseen in Ground::unseen(&sites, j).into_iter().skip(1) {
                            let height = ground.after(&sites, &unseen, |g| g.height_of(&sites[j]));
                            if sites[j].unsure.iter().all(|h| h.to_bits() != height.to_bits()) {
                                sites[j].unsure.push(height);
                            }
                        }
                    }
                }
            }
        }
    }
    // On flat ground, a single one may be the start or the end.
    sites.iter_mut().filter(|s| s.either && s.finished_ms.is_none()).for_each(|s| s.begun_ms = None);
    sites
}

/// Looks for a construction that starts or ends in a frame.
fn step(replay: &ReplayData, ground: &mut Ground, sites: &mut Vec<Site>, changed: &mut Vec<usize>, makers: &Makers, alone: bool, times: &[u32], sum: u32, starts: &[u32], left: &mut u64) {
    let time = times[0];
    // The game goes on by the length of the frame before.
    let lengths: Vec<f32> = times[1..].windows(2).map(|w| w[0].wrapping_sub(w[1]) as f32 / 1000.0).collect();
    let seconds = lengths[0];
    let units = &replay.files.units;
    // What constructions that began before do in this frame.
    let mut risen: Vec<Event> = Vec::new();
    let mut explained = false;
    for k in 0..sites.len() {
        if let Stage::Rising { built, rate } = sites[k].stage {
            let s = &sites[k];
            // The rest of the way to the average height that the ground has by now.
            let mean = ground.mean(&s.under);
            let level = ground.level(s);
            let rise = |ground: &Ground, now: f32| -> Change {
                let share = (now - built) / (LEVELED_AT - built);
                s.under.iter().map(|&c| (c, ground.heights[c] + (mean - ground.heights[c]) * share)).collect()
            };
            // Builders come and go.
            let change = ground.matches(checksum(&level), sum, starts).then(|| (LEVELED_AT, rate, level.clone())).or_else(|| {
                s.rates().chain([(2.3, s.points), (0.0, s.points)]).find_map(|rate| {
                    let now = built + seconds * rate.0 / rate.1;
                    let change = if now < LEVELED_AT { rise(ground, now) } else { return None };
                    ground.matches(checksum(&change), sum, starts).then_some((now, rate, change))
                })
            });
            explained |= change.is_some();
            let (built, rate, change) = change.unwrap_or_else(|| {
                let now = built + seconds * rate.0 / rate.1;
                (now, rate, if now < LEVELED_AT { rise(ground, now) } else { level })
            });
            risen.push(checksum(&change));
            ground.put(&change);
            sites[k].stage = if built < LEVELED_AT { Stage::Rising { built, rate } } else { Stage::Leveled };
            changed.push(k);
        }
    }
    if starts.is_empty() || explained {
        return;
    }
    // What each construction may do in this frame. The latest first: of two in the same place, the earlier one is gone.
    let mut open: Vec<Step> = Vec::new();
    for k in (0..sites.len()).rev() {
        if !matches!(sites[k].stage, Stage::Placed | Stage::Leveled) || changed.contains(&k) {
            continue;
        }
        let gift = GIFTS.iter().find(|g| g.0 == units[sites[k].unit].name).and_then(|g| units.iter().position(|u| u.name == g.1));
        if sites[k].guesses.is_none() {
            let g = ground.guesses(sites, k, gift);
            *left = left.saturating_sub(g.len() as u64 * sites[k].around.len() as u64 * 10);
            sites[k].guesses = Some(g);
        }
        let s = &sites[k];
        let guesses = s.guesses.as_deref().unwrap_or_default();
        *left = left.saturating_sub(guesses.len() as u64 * 20);
        for (guess, g) in guesses.iter().enumerate() {
            open.push(Step { site: k, guess, rising: None, gift: None, event: g.level });
            open.extend(g.with_gift.iter().map(|&event| Step { site: k, guess, rising: None, gift, event }));
            if s.stage == Stage::Placed && g.unseen.iter().all(|u| u.0 != k) {
                // Most frames are as long as others before.
                let mut starts = g.starts.borrow_mut();
                for missed in 0..if g.unseen.is_empty() { lengths.len() } else { 1 } {
                    let lengths = &lengths[..=missed];
                    let key: Vec<u32> = lengths.iter().map(|l| l.to_bits()).collect();
                    if starts.len() > MAX_LENGTHS {
                        starts.clear();
                    }
                    let known = starts.entry(key).or_insert_with(|| {
                        *left = left.saturating_sub(s.under.len() as u64 * 1_000);
                        let rates = s.rates().take(if missed > 0 { COMMON_RATES } else { usize::MAX });
                        rates.filter_map(|rate| ground.begin(s, &g.before, lengths, rate).map(|(change, _)| (rate, checksum(&change)))).collect()
                    });
                    open.extend(known.iter().map(|&(rate, event)| Step { site: k, guess, rising: Some((rate, missed)), gift: None, event }));
                }
            }
        }
    }
    let mut hits: Vec<Step> = open.iter().find(|o| ground.matches(o.event, sum, starts)).cloned().into_iter().collect();
    // Or two things at once: also a construction elsewhere or trained units.
    if hits.is_empty() && !open.is_empty() {
        let mut others: Vec<(Event, Option<&Step>)> = risen.iter().map(|&e| (e, None)).collect();
        others.extend(makers.made(sites, time, alone).into_iter().map(|e| (e, None)));
        others.extend(open.iter().map(|o| (o.event, Some(o))));
        let ways = open.len() * others.len() * 2;
        if ways * starts.len() <= MAX_WAYS {
            *left = left.saturating_sub(ways as u64 * 20);
            'search: for &(event, other) in &others {
                let rest = ground.before(event, sum);
                for o in &open {
                    if other.is_some_and(|b| b.site == o.site || sites[b.site].overlaps(&sites[o.site])) {
                        continue;
                    }
                    if ground.matches(o.event, rest, starts) || other.is_none() && { let rest = ground.before(o.event, sum); ground.matches(event, rest, starts) } {
                        hits = std::iter::once(o).chain(other).cloned().collect();
                        break 'search;
                    }
                }
            }
        }
    }
    for hit in hits {
        let Some(guess) = sites[hit.site].guesses.as_ref().map(|g| g[hit.guess].clone()) else { continue };
        ground.accept(sites, &guess.unseen, time, changed);
        let change = ground.level(&sites[hit.site]);
        if let Some((rate, missed)) = hit.rising {
            let Some((change, built)) = ground.begin(&sites[hit.site], &guess.before, &lengths[..=missed], rate) else { continue };
            ground.put(&change);
            let s = &mut sites[hit.site];
            s.begun_ms = Some(times[missed]);
            s.stage = if built < LEVELED_AT { Stage::Rising { built, rate } } else { Stage::Leveled };
        } else {
            let s = &mut sites[hit.site];
            ground.put(&change);
            if s.stage == Stage::Placed {
                (s.stage, s.begun_ms, s.either) = (Stage::Leveled, Some(time), guess.before.iter().all(|h| h.to_bits() == guess.mean.to_bits()));
            } else if time.saturating_sub(s.begun_ms.unwrap_or(s.placed_ms)) as f32 * FASTEST >= s.points * 1000.0 {
                (s.stage, s.finished_ms, s.height, s.gift) = (Stage::Finished, Some(time), Some(guess.mean), hit.gift);
                s.may_stand_at(time, guess.mean);
            }
        }
        changed.push(hit.site);
    }
}

/// What a construction may do in a frame, for one guess of the ground.
#[derive(Clone)]
struct Step {
    site: usize,
    guess: usize,
    rising: Option<(Rate, usize)>,
    gift: Option<usize>,
    event: Event,
}

/// Units ordered in buildings, by the id of the building.
struct Makers(Vec<(u32, Vec<(u32, u32)>)>);

impl Makers {
    fn new(replay: &ReplayData) -> Self {
        let mut orders: HashMap<u32, Vec<(u32, u32)>> = HashMap::new();
        for a in replay.actions.iter().filter(|a| a.command_id == 2 && !a.details.contains_key("card_name")) {
            let Some(unit) = a.details.get("proto_id").and_then(|v| v.as_u64()) else { continue };
            for &id in &a.selected_ids {
                orders.entry(id).or_default().push((a.time, unit as u32));
            }
        }
        let mut list: Vec<_> = orders.into_iter().collect();
        list.sort_unstable();
        Makers(list)
    }

    /// Everything that may have been trained at some time.
    fn made(&self, sites: &[Site], time: u32, alone: bool) -> Vec<Event> {
        let mut events = Vec::new();
        for (id, orders) in &self.0 {
            let mut units: Vec<u32> = orders.iter().filter(|o| o.0 < time && time - o.0 < ORDER_LASTS_MS).map(|o| o.1).collect();
            units.sort_unstable();
            units.dedup();
            let Some(s) = sites.iter().find(|s| s.id == Some(*id)).filter(|_| !units.is_empty()) else { continue };
            let Some(&(_, height)) = s.heights.last() else { continue };
            for n in if alone { &BATCHES[..1] } else { &BATCHES } {
                events.extend(units.iter().map(|&u| units_made(u, *n, s.x, height, s.z)));
            }
        }
        events
    }
}

/// Writes into the orders when the construction began and ended: `begun_ms` and `finished_ms`.
pub(crate) fn mark(actions: &mut [GameAction], sites: &[Site]) {
    for s in sites {
        let Some(a) = s.action.and_then(|n| actions.get_mut(n)) else { continue };
        for (key, time) in [("begun_ms", s.begun_ms), ("finished_ms", s.finished_ms)] {
            if let Some(time) = time {
                a.details.insert(key.into(), time.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_files::UnitData;

    const PLACE: [f32; 2] = [51.0, 41.0];

    /// Slopes along x by 0.5 a corner. The Barracks is ordered after 2 s.
    fn game() -> ReplayData {
        let mut r = ReplayData::default();
        r.files.units = vec![UnitData { name: "Barracks".into(), radius: [3.5, 3.5], build_points: 0.02, levels_ground: true, ..Default::default() }];
        let t = &mut r.starting_state.terrain;
        (t.tiles_x, t.tiles_z, t.tile_size) = (60, 60, 2.0);
        t.exact_heights = (0..61 * 61).map(|i| (i / 61) as f32 * 0.5).collect();
        let mut a = GameAction { time: 2_000, command_id: 3, player_slot_id: 1, place: Some(PLACE), height_and_facing: Some([12.75, 0.0, 0.0, -1.0]), ..Default::default() };
        a.details.insert("proto_id".into(), 0.into());
        r.actions = vec![a];
        r
    }

    /// Frames of 50 ms, in some of which the ground changes.
    fn record(changes: &[(usize, &Change)]) -> Vec<(u32, u32, u32)> {
        let mut state = 99u32;
        (0..1000).map(|i| {
            state = state.wrapping_mul(214_013).wrapping_add(2_531_011) & 0x7FFF_FFFF;
            let length = if i > 1 { 50 } else { 0 };
            let start = add(add(add(0, length), state >> 16), (i as u32).saturating_sub(1) * 50 + 100);
            let sum = changes.iter().filter(|c| c.0 == i).flat_map(|c| c.1).fold(start, |s, &(c, h)| add(add(s, c as u32), h.to_bits()));
            (i as u32 * 50, sum, 0)
        }).collect()
    }

    #[test]
    fn a_building_levels_the_ground() {
        let ground = Ground::new(&game()).unwrap();
        let under = ground.under(51.0, 41.0, [3.5, 3.5], [0.0, -1.0]);
        // Tiles 23 to 27 by 18 to 22.
        assert_eq!((under.len(), under[0], under[35]), (36, 23 * 61 + 18, 28 * 61 + 23));
        assert_eq!(ground.mean(&under), 12.75);
        let around = ground.around(51.0, 41.0, [3.5, 3.5], [0.0, -1.0]);
        let keeps = |x: usize, z: usize| around.iter().find(|a| a.0 == x * 61 + z).map(|a| a.1);
        assert_eq!((keeps(25, 20), keeps(27, 20), keeps(31, 20)), (Some(0.0), Some(0.0), None));
        // Half a tile or 1.5 off: t = 0.25.
        assert_eq!(keeps(28, 20), Some(0.15625));
        assert_eq!(ground.at(51.0, 41.0), 12.75);
    }

    #[test]
    fn a_turned_building_touches_fewer_tiles() {
        let ground = Ground::new(&game()).unwrap();
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let straight = ground.under(51.0, 41.0, [4.5, 4.5], [0.0, -1.0]).len();
        assert!(ground.under(51.0, 41.0, [0.5, 6.0], [half, half]).len() < straight);
        assert!(Rect { x: 0.0, z: 0.0, r: [1.0, 2.0], facing: [half, half] }.distance(2.0, 2.0) > 0.8);
    }

    #[test]
    fn a_construction_is_followed() {
        let mut r = game();
        let mut ground = Ground::new(&r).unwrap();
        let (mut heights, mut changes) = (Vec::new(), Vec::new());
        for _ in 0..2 {
            let mean = ground.mean(&ground.under(51.0, 41.0, [3.5, 3.5], [0.0, -1.0]));
            let around = ground.around(51.0, 41.0, [3.5, 3.5], [0.0, -1.0]);
            let change: Change = around.iter().map(|&(c, old)| (c, mean * (1.0 - old) + ground.heights[c] * old)).collect();
            ground.put(&change);
            heights.push(mean);
            changes.push(change);
        }
        r.world_checksums = record(&[(100, &changes[0]), (300, &changes[1])]);
        let sites = follow(&r, &Frames::new(&r.world_checksums, &[]).unwrap());
        assert_eq!((sites[0].begun_ms, sites[0].finished_ms, sites[0].height), (Some(5_000), Some(15_000), Some(heights[1])));
        // Other values are no construction.
        r.world_checksums[100].1 ^= 1;
        r.world_checksums[300].1 ^= 1;
        let sites = follow(&r, &Frames::new(&r.world_checksums, &[]).unwrap());
        assert_eq!((sites[0].begun_ms, sites[0].height), (None, None));
    }

    #[test]
    fn slow_starts_and_a_missed_frame_are_followed() {
        let mut r = game();
        // 50 ms are 0.0003125 of it: the ground rises in three frames and is level in the fourth.
        r.files.units[0].build_points = 160.0;
        let mut ground = Ground::new(&r).unwrap();
        // Uneven, so that the average changes a little by rounding.
        r.starting_state.terrain.exact_heights.iter_mut().enumerate().for_each(|(c, h)| *h += (c * 7 % 11) as f32 * 0.013);
        ground.heights = r.starting_state.terrain.exact_heights.iter().map(|&h| h as f32).collect();
        r.actions[0].height_and_facing = Some([ground.at(51.0, 41.0), 0.0, 0.0, -1.0]);
        let under = ground.under(51.0, 41.0, [3.5, 3.5], [0.0, -1.0]);
        let around = ground.around(51.0, 41.0, [3.5, 3.5], [0.0, -1.0]);
        let mut changes: Vec<Change> = Vec::new();
        for n in 0..5 {
            let mean = ground.mean(&under);
            let (from, to) = (0.0003125 * n as f32, 0.0003125 * (n + 1) as f32);
            changes.push(if n < 3 {
                under.iter().map(|&c| (c, ground.heights[c] + (mean - ground.heights[c]) * ((to - from) / (0.001 - from)))).collect()
            } else {
                around.iter().map(|&(c, old)| (c, mean * (1.0 - old) + ground.heights[c] * old)).collect()
            });
            ground.put(&changes[n]);
        }
        r.world_checksums = record(&[(100, &changes[0]), (101, &changes[1]), (102, &changes[2]), (103, &changes[3]), (400, &changes[4])]);
        let run = |r: &ReplayData| { let s = &follow(r, &Frames::new(&r.world_checksums, &[]).unwrap())[0]; (s.begun_ms, s.finished_ms) };
        assert_eq!(run(&r), (Some(5_000), Some(20_000)));
        // The first frame can be missed.
        r.world_checksums[100].1 ^= 1;
        assert_eq!(run(&r), (Some(5_000), Some(20_000)));
    }

    #[test]
    fn on_flat_ground_the_start_is_known_once_the_end_is_seen() {
        let mut r = game();
        r.starting_state.terrain.exact_heights.iter_mut().for_each(|h| *h = 2.0);
        r.actions[0].height_and_facing = Some([2.0, 0.0, 0.0, -1.0]);
        let ground = Ground::new(&r).unwrap();
        let change: Change = ground.around(51.0, 41.0, [3.5, 3.5], [0.0, -1.0]).iter().map(|&(c, _)| (c, 2.0)).collect();
        for (frames, expected) in [(vec![100], None), (vec![100, 300], Some((5_000, 15_000)))] {
            r.world_checksums = record(&frames.iter().map(|&f| (f, &change)).collect::<Vec<_>>());
            let sites = follow(&r, &Frames::new(&r.world_checksums, &[]).unwrap());
            let mut actions = r.actions.clone();
            mark(&mut actions, &sites);
            let time = |key: &str| actions[0].details.get(key).and_then(|v| v.as_u64());
            assert_eq!(time("begun_ms").zip(time("finished_ms")), expected);
            assert_eq!(time("begun_ms").is_some(), expected.is_some());
        }
    }

    #[test]
    fn odd_values_do_no_harm() {
        let mut r = game();
        for (place, facing) in [([f32::NAN, 5.0], 1.0), ([f32::INFINITY, 1e30], 1.0), ([1e-30, 1e30], f32::NAN), ([119.9, 119.9], 0.7), ([51.0, 41.0], f32::INFINITY)] {
            r.actions.push(GameAction { place: Some(place), height_and_facing: Some([f32::NAN, facing, 0.0, facing]), ..r.actions[0].clone() });
        }
        r.world_checksums = record(&[(100, &vec![(5, f32::NAN)])]);
        r.world_checksums.push((u32::MAX, 1, 1));
        r.world_checksums.push((0, 1, 1));
        let run = |r: &ReplayData| follow(r, &Frames::new(&r.world_checksums, &[]).unwrap()).len();
        assert!(run(&r) > 0);
        r.starting_state.terrain.tiles_x = 0;
        r.starting_state.terrain.exact_heights.truncate(61);
        assert_eq!(run(&r), 0);
    }
}
