//! Finds out from the desync checksums when a technology, an age or a shipment was completed.
//!
//! Checksum 7 of a frame covers the technologies of all players (spec, section 4.6). It is a CRC32
//! of everything that changed, so for each order that may have been completed by then, the value
//! the frame would have can be computed from the game's own tech tree and compared. A match is
//! as good as certain; no match means nothing, because not every change can be computed.

use crate::checksum::{add, LABEL, TABLE};
use crate::types::ReplayData;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// A technology in the game's tech tree. Its position in the list is its id.
#[derive(Debug, Clone, Default)]
pub struct TreeTech {
    pub name: String,
    /// Seconds.
    pub research_points: f32,
    /// All resources together; a card costs 1 shipment.
    pub cost: f32,
    pub flags: Vec<String>,
    pub effects: Vec<TreeEffect>,
}

#[derive(Debug, Clone, Default)]
pub struct TreeEffect {
    pub kind: String,
    pub target_kind: String,
    pub target: String,
    pub status: String,
    pub tech: String,
    pub required_tech: String,
    pub all_actions: bool,
    pub new_name: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TechTree {
    pub techs: Vec<TreeTech>,
    /// Per civ, counted from 0: the technology that each age ("Age0" to "Age4") starts.
    pub age_techs: Vec<HashMap<String, String>>,
}

/// Kinds of effects, by their number in the game.
const EFFECTS: [(&str, u32); 32] = [
    ("SetName", 0), ("Sound", 1), ("TextOutput", 2), ("TextOutputAll", 3), ("Data", 6), ("SharedLOS", 7), ("InitiateRevolution", 11),
    ("TransformUnit", 13), ("ResourceExchange", 14), ("SetOnBuildingDeathTech", 15), ("Data2", 16), ("CommandAdd", 17), ("CommandRemove", 19),
    ("CreatePower", 20), ("AddHomeCityCard", 21), ("TextOutputTechName", 2), ("ResetHomeCityCardCount", 23), ("RandomTech", 24),
    ("TextEffectOutput", 25), ("SetOnShipmentSentTech", 26), ("ResourceInventoryExchange", 27), ("AddTrickleByResource", 28),
    ("ResourceExchange2", 29), ("RevertRevolution", 30), ("ReplaceUnit", 31), ("ForbidTech", 32), ("ResetResendableCards", 33), ("SetOnTechResearchedTech", 34),
    ("UIAlert", 35), ("ResetActiveOnce", 36), ("TechSlot", 37), ("HomeCityCardMakeInfinite", 38),
];
const SET_AGE: u32 = 4;
const TECH_STATUS: u32 = 5;

/// Place of each flag among the values that follow the id of a technology: 0 is its research
/// points, 1 the percentage done, 2 the cost, the rest flags.
const FLAGS: [(&str, usize); 96] = [
    ("DynamicCost", 11), ("AgeUpgrade", 12), ("HideFromDetailHelp", 13), ("Shadow", 14), ("UpgradeTech", 20), ("HomeCity", 21), ("TeamTech", 22),
    ("OrPrereqs", 24), ("UniqueTech", 26), ("CountsTowardEconomicScore", 27), ("CountsTowardMilitaryScore", 28), ("NativeDance", 30),
    ("RevoltTech", 31), ("YPInfiniteTech", 32), ("CheckLandHCGatherPoint", 33), ("CheckWaterHCGatherPoint", 34), ("YPNeverLastInLine", 35),
    ("YPNauticalTPOnly", 36), ("YPLandTPOnly", 37), ("YPCheckPopCap", 38), ("YPUseBigButton2", 39), ("YPUseBigButton3", 40),
    ("YPAlwaysDisableButtonInGrid", 41), ("YPUseBigHugeButton", 42), ("YPConsulateTech", 43), ("YPForceUnapply", 44),
    ("YPNeverObtainableAfterUse", 45), ("YPMonasteryTech", 46), ("YPCapturableTradeRouteUpgradeTech", 47), ("YPGridShiftRowRightOne", 48),
    ("YPSequesterTech", 49), ("YPConsulateImprovement", 50), ("ypConsulateImprovementImperial", 51), ("YPNativeImprovement", 52),
    ("YPWondersColonial", 53), ("YPWondersFortress", 54), ("YPWondersIndustrial", 55), ("YPWondersImperial", 56), ("YPBlockade", 57),
    ("YPNoTextMessage", 58), ("YPIgnorePopCostBuildLimitFreeHCUnitIfTechObtainable", 59), ("YPRecalcHCTrainQueuePointsWhenShipped", 60),
    ("DEForceUniqueInstancePrereqUpdate", 61), ("DEDisplayAsAge0Prereq", 62), ("DEDisplayAsAge1Prereq", 63), ("DEDisplayAsAge2Prereq", 64),
    ("DEDisplayAsAge3Prereq", 65), ("DEDisplayAsAge4Prereq", 66), ("DEForceLegacyIgnoreBehavior", 67), ("FakeAgeUpgrade", 68),
    ("DEIgnorePopCostBuildLimitFreeHCUnitByCount", 69), ("DETradeRouteUpgrade", 70), ("DEHCCardDynamicCount", 71), ("DEHCCardForcePopCheck", 72),
    ("DECostConvertToInfluence", 73), ("DENativeUnitUpgrade", 74), ("DEUsesValueText", 75), ("DEAllegianceUnlock", 76), ("DEUseMediumButton", 77),
    ("DECheckBuildLimit", 78), ("DEUseMediumButton2", 79), ("DEUseMediumButton3", 80), ("DENoTextMessageIfFree", 81),
    ("DEHCCardDynamicCountResource", 82), ("DEAfricanSpecialTech", 83), ("DEAccumulateUnitCount", 84), ("DEDoNotCheckUnitCapWhenShipping", 85),
    ("DEDoNotAllowDuringNoRush", 86), ("DERevertRevolution", 87), ("DESubRevolution", 88), ("DEAge1Revolution", 89), ("DEAge2Revolution", 90),
    ("DENonStandardRevolution", 91), ("DEHideAdvancedRollover", 92), ("DETradeMonopolyCondition", 93), ("DEUpdatePopulationCount", 94),
    ("DEUnobtainableAfterActive", 95), ("DEBuildLimitUnitCap", 96), ("DEForceCostUpdate", 97), ("DEMarketTechnology", 98),
    ("DEFarmingTechnology", 99), ("DEFakeCard", 100), ("DEShipmentPlaySound", 101), ("DEPlayerTechCostAbsolute", 102), ("DEHospitalTechnology", 103),
    ("DESetObtainableIfFailed", 104), ("DECheckForValidCards", 105), ("DERiverTPOnly", 106), ("DEColonialMercShipment", 107),
    ("DEFortressMercShipment", 108), ("DEIndustrialMercShipment", 109), ("DEIndustrialRepeatMercShipment", 110), ("DECompanyMercShipment", 111),
    ("DEDoNotAllowIfRevolted", 112), ("DERequiresImperialAge", 113), ("DEForceUnapplyIfActive", 114),
];

/// How many values follow the id of a technology in a build. New flags went to the end. None for
/// builds between or after the ones checked.
fn values_per_tech(build: u32) -> Option<usize> {
    match build {
        201020..=201696 => Some(98),
        205665..=208935 => Some(114),
        214822..=254934 => Some(115),
        270052..=386756 => Some(116),
        608133..=608630 => Some(120),
        _ => None,
    }
}

const NONE: u32 = u32::MAX;

/// Moves a checksum over a number of zero values, forward or back, in a few steps.
struct Shift {
    forward: Vec<[[u32; 256]; 4]>,
    back: Vec<[[u32; 256]; 4]>,
}

impl Shift {
    fn new() -> Self {
        let mut high = [0u8; 256];
        TABLE.iter().enumerate().for_each(|(i, v)| high[(v >> 24) as usize] = i as u8);
        let undo = |sum: u32| (0..4).fold(sum, |s, _| {
            let i = high[(s >> 24) as usize];
            (s ^ TABLE[i as usize]) << 8 | i as u32
        });
        Shift { forward: Self::powers(|s| add(s, 0)), back: Self::powers(undo) }
    }

    fn powers(one: impl Fn(u32) -> u32) -> Vec<[[u32; 256]; 4]> {
        let table = |f: &dyn Fn(u32) -> u32| {
            let mut t = [[0u32; 256]; 4];
            (0..4).for_each(|b| (0..256).for_each(|v| t[b][v] = f((v as u32) << (8 * b))));
            t
        };
        let mut all = vec![table(&one)];
        for i in 0..13 {
            let next = table(&|v| Self::apply(&all[i], Self::apply(&all[i], v)));
            all.push(next);
        }
        all
    }

    fn apply(t: &[[u32; 256]; 4], s: u32) -> u32 {
        t[0][(s & 255) as usize] ^ t[1][(s >> 8 & 255) as usize] ^ t[2][(s >> 16 & 255) as usize] ^ t[3][(s >> 24) as usize]
    }

    fn over(powers: &[[[u32; 256]; 4]], sum: u32, values: usize) -> u32 {
        powers.iter().enumerate().filter(|(i, _)| values >> i & 1 == 1).fold(sum, |s, (_, t)| Self::apply(t, s))
    }

    fn forward(&self, sum: u32, values: usize) -> u32 {
        Self::over(&self.forward, sum, values)
    }

    fn back(&self, sum: u32, values: usize) -> u32 {
        Self::over(&self.back, sum, values)
    }
}

/// The values of one step, as their checksum from 0 and how many they are.
#[derive(Clone, Copy, Default)]
struct Values {
    sum: u32,
    count: usize,
}

impl Values {
    fn push(&mut self, value: u32) {
        self.sum = add(self.sum, value);
        self.count += 1;
    }
}

enum Effect {
    Plain([u32; 5]),
    /// Changes something about a technology.
    About([u32; 5], usize),
    Status(u32, usize),
    Age(String),
    Unknown,
}

/// A technology whose state was changed by another: (id, status), 2 is active.
type Child = (usize, u32, bool);

/// One way in which the effects of a technology can appear in the checksum.
struct Variant {
    values: Values,
    children: Vec<Child>,
    /// For a shipment, the checksums of a frame in which nothing else changed.
    alone: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Completed {
    pub slot: u32,
    pub tech: usize,
    pub card: bool,
}

/// What a frame turned out to contain.
#[derive(Debug, Clone, Default)]
pub struct Frame {
    pub time: u32,
    pub sum: u32,
    pub explained: bool,
    pub completed: Vec<Completed>,
}

/// The state of technologies after they changed, by player: (id, checksum of its values without the id).
type Nodes = Vec<(u32, usize, u32)>;

struct Decoder<'a> {
    tree: &'a TechTree,
    ids: HashMap<String, usize>,
    units: HashMap<String, u32>,
    shift: Shift,
    players: u32,
    size: usize,
    /// Technologies that a player already has an entry of; the others get one when first mentioned.
    known: HashMap<u32, HashSet<usize>>,
    ages: HashMap<u32, HashMap<String, usize>>,
    effects: HashMap<usize, Rc<Vec<Effect>>>,
    variants: HashMap<(Completed, u8, Vec<bool>), Rc<Vec<Variant>>>,
}

/// A bound on the values computed for one game, which keeps chance matches below 1 in 1,000 games.
const MAX_TRIALS: u64 = 4_000_000;

impl<'a> Decoder<'a> {
    fn flag(&self, name: &str) -> Option<usize> {
        FLAGS.iter().find(|f| f.0 == name).map(|f| f.1).filter(|&i| i < self.size)
    }

    fn effects(&mut self, tech: usize) -> Rc<Vec<Effect>> {
        if let Some(found) = self.effects.get(&tech) {
            return found.clone();
        }
        let id = |name: &str| self.ids.get(&name.to_ascii_lowercase()).copied();
        let list: Vec<Effect> = self.tree.techs[tech].effects.iter().filter_map(|e| Some(match e.kind.as_str() {
            "TechStatus" => Effect::Status(match e.status.as_str() { "active" => 2, "obtainable" => 1, _ => 0 }, id(&e.target)?),
            "SetAge" => Effect::Age(e.target.clone()),
            kind => {
                let Some(code) = EFFECTS.iter().find(|k| k.0 == kind).map(|k| k.1) else { return Some(Effect::Unknown) };
                let values = match e.target_kind.as_str() {
                    "Player" => [code, 2, code, NONE, 0x22],
                    // Units and technologies that the build does not have are left out.
                    "ProtoUnit" => [code, 1, code, *self.units.get(&e.target.to_ascii_lowercase())?, if e.all_actions { 0x61 } else { 0x21 }],
                    "Tech" => [code, 4, code, id(&e.target)? as u32, 0x24],
                    "" if kind == "SetName" && !e.new_name => return None,
                    "" => [code, 8, code, NONE, 0x28],
                    _ => return Some(Effect::Unknown),
                };
                // Data that depends on a technology does not count, only a name that does.
                let about = match kind {
                    "SetName" => id(&e.tech).or(id(&e.required_tech)),
                    _ if e.target_kind == "Tech" => id(&e.target),
                    _ => None,
                };
                about.map_or(Effect::Plain(values), |t| Effect::About(values, t))
            }
        })).collect();
        let list = Rc::new(list);
        self.effects.insert(tech, list.clone());
        list
    }

    /// A new entry of a technology.
    fn create(&self, tech: usize, to: &mut Values) -> Option<()> {
        let mut flags = vec![0u32; self.size - 3];
        for i in [9, 15] {
            flags[i - 3] = 1;
        }
        for f in &self.tree.techs[tech].flags {
            flags[self.flag(f)? - 3] = 1;
        }
        to.push(tech as u32);
        to.push(tech as u32);
        flags.iter().for_each(|&f| to.push(f));
        Some(())
    }

    /// Technologies that the effects mention, in order, with the status they get.
    fn mentions(&mut self, slot: u32, tech: usize, depth: usize, found: &mut Vec<Child>) {
        if depth > 8 {
            return;
        }
        for e in self.effects(tech).iter() {
            match e {
                Effect::About(_, t) => found.push((*t, 9, false)),
                Effect::Status(status, t) => {
                    found.push((*t, *status, false));
                    if *status == 2 {
                        self.mentions(slot, *t, depth + 1, found);
                    }
                }
                Effect::Age(age) => if let Some(&t) = self.ages.get(&slot).and_then(|a| a.get(age)) {
                    found.push((t, 2, false));
                    self.mentions(slot, t, depth + 1, found);
                },
                _ => {}
            }
        }
    }

    /// Adds the effects of a technology. `new` says of each technology mentioned whether it gets an entry.
    fn apply(&mut self, slot: u32, tech: usize, new: &mut dyn Iterator<Item = bool>, to: &mut Values, depth: usize) -> Option<()> {
        let list = self.effects(tech);
        to.push(slot);
        to.push(list.len() as u32);
        if depth > 8 {
            return None;
        }
        for e in list.iter() {
            match e {
                Effect::Unknown => return None,
                Effect::Plain(values) => values.iter().for_each(|&v| to.push(v)),
                Effect::About(values, t) => {
                    values[..2].iter().for_each(|&v| to.push(v));
                    if new.next()? {
                        self.create(*t, to)?;
                    }
                    values[2..].iter().for_each(|&v| to.push(v));
                }
                Effect::Status(..) | Effect::Age(_) => {
                    let (code, status, t, end) = match e {
                        Effect::Status(status, t) => (TECH_STATUS, *status, *t, 0x28),
                        Effect::Age(age) => (SET_AGE, 2, *self.ages.get(&slot)?.get(age)?, 8),
                        _ => return None,
                    };
                    to.push(code);
                    to.push(8);
                    if new.next()? {
                        self.create(t, to)?;
                    }
                    [slot, LABEL, status, t as u32].iter().for_each(|&v| to.push(v));
                    if status == 2 {
                        self.apply(slot, t, new, to, depth + 1)?;
                    }
                    [code, NONE, end].iter().for_each(|&v| to.push(v));
                }
            }
        }
        Some(())
    }

    /// The effects as the changes so far let expect them (level 0), with one wrong guess about which
    /// technologies are new, or none new at all (1), and with two (2).
    fn variants(&mut self, what: Completed, level: u8) -> Rc<Vec<Variant>> {
        let Completed { slot, tech, card } = what;
        let mut mentioned = Vec::new();
        self.mentions(slot, tech, 0, &mut mentioned);
        let mut known = self.known.get(&slot).cloned().unwrap_or_default();
        let expected: Vec<bool> = mentioned.iter().map(|c| known.insert(c.0)).collect();
        let key = (what, level, expected);
        if let Some(found) = self.variants.get(&key) {
            return found.clone();
        }
        let expected = &key.2;
        let n = expected.len();
        let but = |wrong: &[usize]| { let mut p = expected.clone(); wrong.iter().for_each(|&i| p[i] = !p[i]); p };
        let patterns: Vec<Vec<bool>> = match level {
            0 => vec![expected.clone()],
            1 => (0..n.min(24)).map(|i| but(&[i])).chain((n > 2 && expected.contains(&true)).then(|| vec![false; n])).collect(),
            _ if n > 14 => Vec::new(),
            _ => (0..n).flat_map(|i| (i + 1..n).map(move |j| [i, j])).map(|two| but(&two)).collect(),
        };
        let list: Vec<Variant> = patterns.into_iter().filter_map(|new| {
            let mut values = Values::default();
            self.apply(slot, tech, &mut new.iter().copied(), &mut values, 0)?;
            let children: Vec<Child> = mentioned.iter().zip(&new).map(|(c, &new)| (c.0, c.1, new)).collect();
            let mut alone = Vec::new();
            if card {
                let own = self.own_node(what);
                for nodes in self.child_nodes(slot, &children) {
                    alone.extend(own.iter().map(|o| self.listing(values.sum, &nodes.iter().chain([o]).copied().collect())));
                }
            }
            Some(Variant { values, children, alone })
        }).collect();
        let list = Rc::new(list);
        self.variants.insert(key, list.clone());
        list
    }

    /// Checksum of the values of a technology after its id, on their own.
    fn node(&self, tech: usize, set: &[usize], done: bool) -> Option<u32> {
        let t = &self.tree.techs[tech];
        let mut values = vec![0u32; self.size];
        values[..3].copy_from_slice(&[t.research_points.to_bits(), if done { 100 } else { 0 }, t.cost.to_bits()]);
        for &i in set {
            values[i] ^= 1;
        }
        for f in &t.flags {
            values[self.flag(f)?] ^= 1;
        }
        Some(values.iter().fold(0, |s, &v| add(s, v)))
    }

    /// Both forms that the entry of a completed technology can have.
    fn own_node(&self, c: Completed) -> Vec<(u32, usize, u32)> {
        let set: &[usize] = if c.card { &[3, 4, 6, 8, 9, 15, 18] } else { &[3, 4, 6, 8, 9, 15, 18, 23] };
        let other: Vec<usize> = set.iter().copied().chain([19]).collect();
        [set, &other].iter().filter_map(|s| Some((c.slot, c.tech, self.node(c.tech, s, true)?))).collect()
    }

    /// Ways in which the technologies changed by another one appear in the next listing.
    fn child_nodes(&self, slot: u32, children: &[Child]) -> Vec<Nodes> {
        let mut all: Vec<Nodes> = vec![Vec::new()];
        for &(tech, status, new) in children {
            let node = |set: &[usize], done| self.node(tech, set, done).map(|sum| (slot, tech, sum));
            let created = node(&[9, 15], false);
            let ways = match (status, new) {
                (2, true) => vec![node(&[3, 4, 8, 9, 15], true)],
                (2, false) => vec![node(&[3, 4, 6, 8, 9, 15], true), node(&[3, 4, 6, 8, 9, 15, 19], true), None],
                (1, true) => vec![created, None],
                _ => vec![None, created],
            };
            all = ways.iter().flat_map(|w| all.iter().map(move |a| a.iter().copied().chain(*w).collect())).take(64).collect();
        }
        all
    }

    /// The listing that ends each frame: every player, each with the technologies that changed.
    fn listing(&self, start: u32, nodes: &Nodes) -> u32 {
        let mut nodes = nodes.clone();
        nodes.sort_unstable();
        nodes.dedup_by_key(|n| (n.0, n.1));
        let mut sum = start;
        for slot in 0..self.players {
            sum = add(add(sum, slot), self.tree.techs.len() as u32);
            for n in nodes.iter().filter(|n| n.0 == slot) {
                sum = self.shift.forward(add(sum, n.1 as u32), self.size) ^ n.2;
            }
        }
        sum
    }

    fn learn(&mut self, c: Completed) {
        let mut mentioned = vec![(c.tech, 2, false)];
        self.mentions(c.slot, c.tech, 0, &mut mentioned);
        self.known.entry(c.slot).or_default().extend(mentioned.iter().map(|m| m.0));
    }
}

/// An order that may lead to a completed technology.
struct Order {
    index: usize,
    time: u32,
    what: Completed,
    takes: u32,
}

/// Reads the frames in which technologies changed, in order. Empty if nothing fits.
pub fn read(replay: &ReplayData, units: &[String]) -> Vec<Frame> {
    let size = values_per_tech(replay.build_number.parse().unwrap_or(0)).or_else(|| {
        // The right number explains by far the most.
        let explained = |size: &usize| read_sized(replay, units, *size, 40).iter().flatten().filter(|f| f.explained).count();
        (98..=130).max_by_key(explained)
    });
    size.and_then(|size| read_sized(replay, units, size, usize::MAX)).unwrap_or_default()
}

/// As `read`, for a number of values per technology and at most `limit` frames.
fn read_sized(replay: &ReplayData, units: &[String], size: usize, limit: usize) -> Option<Vec<Frame>> {
    let tree = &replay.files.tech_tree;
    let count = tree.techs.len() as u32;
    if count == 0 || units.is_empty() || replay.tech_checksums.is_empty() {
        return None;
    }
    let mut often: HashMap<u32, u32> = HashMap::new();
    replay.tech_checksums.iter().for_each(|c| *often.entry(c.1).or_default() += 1);
    let usual = *often.iter().max_by_key(|e| e.1)?.0;
    let (mut sum, mut players) = (0, 0);
    while sum != usual {
        if players > 12 {
            return None;
        }
        sum = add(add(sum, players), count);
        players += 1;
    }

    let mut names = HashMap::new();
    for (id, name) in units.iter().enumerate() {
        names.entry(name.to_ascii_lowercase()).or_insert(id as u32);
    }
    let ids = tech_ids(tree);
    let ages = replay.players.iter().filter_map(|p| {
        let techs = tree.age_techs.get((p.civ_id as usize).checked_sub(1)?)?;
        Some((p.slot_id, techs.iter().filter_map(|(age, t)| Some((age.clone(), *ids.get(&t.to_ascii_lowercase())?))).collect()))
    }).collect();
    let known = replay.starting_state.players.iter().map(|p| (p.slot_id, p.changed_techs.iter().map(|&t| t as usize).collect())).collect();
    let mut d = Decoder {
        tree, ids, units: names, shift: Shift::new(), players, size,
        known, ages, effects: HashMap::new(), variants: HashMap::new(),
    };

    let cheats = replay.actions.iter().any(|a| a.command_id == 44);
    let orders = orders(replay, &d.ids);
    let mut frames = Vec::new();
    let mut done: HashSet<Completed> = HashSet::new();
    // The listing of the next frame, and which of several candidates it would prove.
    let mut next: (usize, Vec<(Nodes, Option<Completed>)>) = (0, Vec::new());
    let mut unclear: Option<usize> = None;
    let mut trials = 0u64;
    let mut before = usual;
    for (index, &(time, sum)) in replay.tech_checksums.iter().enumerate() {
        let steady = std::mem::replace(&mut before, sum);
        if sum == usual || often[&sum] > 30 {
            continue;
        }
        if frames.len() == limit {
            break;
        }
        let mut frame = Frame { time, sum, ..Default::default() };
        let expected = if next.0 == index { std::mem::take(&mut next.1) } else { Vec::new() };
        let mut starts: Vec<(u32, Nodes, Option<Completed>)> = expected.into_iter().map(|(n, who)| (d.listing(0, &n), n, who)).collect();
        if starts.is_empty() {
            starts.push((usual, Vec::new(), None));
        }
        if often[&steady] > 30 && steady != usual {
            starts.push((steady, Vec::new(), None));
        }
        let mut candidates: Vec<Completed> = Vec::new();
        for o in orders.iter().take_while(|o| o.time <= time) {
            let since = time - o.time;
            let soon = if o.what.card { (o.takes * 9 / 10).min(39_000) } else { o.takes / 5 };
            let repeats = o.what.card || tree.techs[o.what.tech].flags.iter().any(|f| f == "YPInfiniteTech");
            if (since + 50 < soon && !cheats) || (!repeats && done.contains(&o.what)) || candidates.contains(&o.what) {
                continue;
            }
            candidates.push(o.what);
        }

        // What was completed with the technologies it changed, and what that says about the frame before.
        type Found = (Vec<(Completed, Vec<Child>)>, Option<Completed>);
        let (mut found, mut shipped): (Vec<Found>, Vec<Found>) = Default::default();
        for (value, _, who) in &starts {
            if *value == sum {
                found.push((Vec::new(), *who));
            }
        }
        let mut first: Vec<(Completed, Rc<Vec<Variant>>)> = Vec::new();
        for level in 0..3 {
            if !found.is_empty() || trials > MAX_TRIALS {
                break;
            }
            let ways: Vec<(Completed, Rc<Vec<Variant>>)> = candidates.iter().map(|&c| (c, d.variants(c, level))).collect();
            // The effects of research come after the listing: undo them and see whether it is one of the expected.
            for (c, variants) in ways.iter().filter(|w| !w.0.card) {
                for v in variants.iter() {
                    let end = d.shift.back(sum ^ v.values.sum, v.values.count);
                    trials += starts.len() as u64;
                    for (_, _, who) in starts.iter().filter(|s| s.0 == end) {
                        if !found.iter().any(|f| f.0[0].0 == *c && f.1 == *who) {
                            found.push((vec![(*c, v.children.clone())], *who));
                        }
                    }
                }
            }
            // A shipment changes things before the listing and is in it itself.
            for (c, variants) in ways.iter().filter(|w| w.0.card && found.is_empty()) {
                let own = d.own_node(*c);
                for v in variants.iter() {
                    trials += v.alone.len() as u64;
                    let mut fits: Vec<Option<Completed>> = Vec::new();
                    if starts[0].1.is_empty() && v.alone.contains(&sum) {
                        fits.push(starts[0].2);
                    }
                    // Right after research, its entry is in the same listing.
                    for (_, nodes, who) in starts.iter().filter(|s| level == 0 && !s.1.is_empty()) {
                        for children in d.child_nodes(c.slot, &v.children) {
                            trials += own.len() as u64;
                            let fit = |o| d.listing(v.values.sum, &nodes.iter().chain(&children).chain([o]).copied().collect()) == sum;
                            if own.iter().any(fit) {
                                fits.push(*who);
                            }
                        }
                    }
                    if let (Some(who), false) = (fits.first(), shipped.iter().any(|f| f.0[0].0 == *c)) {
                        shipped.push((vec![(*c, Vec::new())], *who));
                    }
                }
            }
            found.append(&mut shipped);
            if level == 0 {
                first = ways;
            }
        }
        if found.is_empty() {
            // Two technologies in one frame.
            let first: Vec<(u32, Completed, &Variant)> = first.iter().filter(|w| !w.0.card).filter_map(|w| Some((w.0, w.1.first()?)))
                .map(|(c, v)| (d.shift.back(sum ^ v.values.sum, v.values.count), c, v)).collect();
            for (after, c, v) in &first {
                for (_, c2, v2) in first.iter().filter(|f| f.1 != *c) {
                    let end = d.shift.back(after ^ v2.values.sum, v2.values.count);
                    trials += starts.len() as u64;
                    for (_, _, who) in starts.iter().filter(|s| s.0 == end) {
                        found.push((vec![(*c2, v2.children.clone()), (*c, v.children.clone())], *who));
                    }
                }
            }
        }

        // What the frame before was about, if only its technologies' entries told.
        if let Some(earlier) = unclear.take() {
            let mut proven: Vec<Completed> = found.iter().filter_map(|f| f.1).collect();
            proven.sort_unstable();
            proven.dedup();
            if let [c] = proven[..] {
                let f: &mut Frame = &mut frames[earlier];
                f.completed = vec![c];
                done.insert(c);
                d.learn(c);
            }
        }
        frame.explained = !found.is_empty();
        let mut sets: Vec<Vec<Completed>> = found.iter().map(|f| { let mut s: Vec<_> = f.0.iter().map(|c| c.0).collect(); s.sort_unstable(); s }).collect();
        sets.sort_unstable();
        sets.dedup();
        let research = found.first().is_some_and(|f| f.0.iter().any(|c| !c.0.card));
        if let [set] = &sets[..] {
            frame.completed = set.clone();
        } else if sets.len() > 1 && sets.iter().all(|s| s.len() == 1) {
            unclear = Some(frames.len());
        }
        if research {
            next = (index + 1, Vec::new());
            for f in &found {
                let mut all: Vec<Nodes> = vec![Vec::new()];
                for (c, children) in &f.0 {
                    let own = d.own_node(*c);
                    let children = d.child_nodes(c.slot, children);
                    let mut longer = Vec::new();
                    for (a, n) in all.iter().flat_map(|a| children.iter().map(move |n| (a, n))) {
                        longer.extend(own.iter().map(|o| a.iter().chain(n).chain([o]).copied().collect::<Nodes>()));
                    }
                    longer.truncate(256);
                    all = longer;
                }
                next.1.extend(all.into_iter().map(|n| (n, unclear.is_some().then(|| f.0[0].0))));
            }
        }
        for &c in &frame.completed {
            done.insert(c);
            d.learn(c);
        }
        frames.push(frame);
    }
    log::debug!("tech checksums: {} of {} frames read, {trials} trials", frames.iter().filter(|f| f.explained).count(), frames.len());
    Some(frames)
}

fn orders(replay: &ReplayData, ids: &HashMap<String, usize>) -> Vec<Order> {
    replay.actions.iter().enumerate().filter_map(|(index, a)| {
        let (key, card) = match a.command_id { 1 => ("tech_name", false), 2 => ("card_name", true), _ => return None };
        let tech = *ids.get(&a.details.get(key)?.as_str()?.to_ascii_lowercase())?;
        // A shipment takes 40 s, but mostly 13 s if the game starts in a late age, as in a deathmatch.
        let takes = if card && replay.settings.starting_age_id >= 3 { 12_800 } else { (replay.files.tech_tree.techs[tech].research_points * 1000.0) as u32 };
        Some(Order { index, time: a.time, what: Completed { slot: a.player_slot_id, tech, card }, takes })
    }).collect()
}

/// An order and what it led to are this long apart, give or take, plus the time it takes.
const TOLERANCE_MS: u32 = 1200;

/// Adds `done_ms`, the time of completion, to every order of a technology, age or shipment that was completed for
/// certain. Of several orders for the same, it goes to the one that fits the usual time best, else (the order
/// waited in line, or something made it faster) to the last one early enough, else to the last one.
pub fn mark_done(replay: &mut ReplayData, units: &[String]) {
    let frames = read(replay, units);
    if frames.is_empty() {
        return;
    }
    let orders = orders(replay, &tech_ids(&replay.files.tech_tree));
    let mut taken: HashSet<usize> = HashSet::new();
    for frame in &frames {
        for c in &frame.completed {
            let free: Vec<&Order> = orders.iter().filter(|o| o.what == *c && o.time <= frame.time && !taken.contains(&o.index)).collect();
            let off = |o: &Order| (o.time + o.takes).abs_diff(frame.time);
            let order = free.iter().filter(|o| off(o) <= TOLERANCE_MS).min_by_key(|o| off(o))
                .or(free.iter().rev().find(|o| o.time + o.takes <= frame.time)).or(free.last());
            if let Some(o) = order {
                taken.insert(o.index);
                replay.actions[o.index].details.insert("done_ms".into(), frame.time.into());
            }
        }
    }
}

fn tech_ids(tree: &TechTree) -> HashMap<String, usize> {
    let mut ids = HashMap::new();
    for (i, t) in tree.techs.iter().enumerate() {
        ids.entry(t.name.to_ascii_lowercase()).or_insert(i);
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{GameAction, Player};

    fn crc(values: &[u32]) -> u32 {
        values.iter().fold(0, |s, &v| add(s, v))
    }

    fn effect(kind: &str, target_kind: &str, target: &str, status: &str) -> TreeEffect {
        TreeEffect { kind: kind.into(), target_kind: target_kind.into(), target: target.into(), status: status.into(), ..Default::default() }
    }

    /// Two technologies with the same effects, a third with an effect on another one, and a card.
    fn game() -> (ReplayData, Vec<String>) {
        let tech = |name: &str, seconds: f32, cost: f32, flags: &[&str], effects: Vec<TreeEffect>| TreeTech {
            name: name.into(), research_points: seconds, cost, flags: flags.iter().map(|f| f.to_string()).collect(), effects,
        };
        let mut r = ReplayData { build_number: "386756".into(), ..Default::default() };
        r.files.tech_tree.techs = vec![
            tech("Nets", 30.0, 200.0, &[], vec![effect("Data", "ProtoUnit", "Boat", "")]),
            tech("Hooks", 30.0, 100.0, &[], vec![effect("Data", "ProtoUnit", "boat", "")]),
            tech("Sails", 20.0, 50.0, &[], vec![effect("TechStatus", "", "Rudder", "obtainable"), effect("Data", "ProtoUnit", "NotInThisBuild", "")]),
            tech("Rudder", 10.0, 50.0, &["Shadow"], vec![]),
            tech("Crates", 40.0, 1.0, &["HomeCity"], vec![effect("Data", "Player", "", "")]),
        ];
        r.players = vec![Player { slot_id: 1, civ_id: 1, ..Default::default() }];
        let order = |time, command_id, key: &str, name: &str| {
            let mut a = GameAction { time, command_id, player_slot_id: 1, ..Default::default() };
            a.details.insert(key.into(), name.into());
            a
        };
        r.actions = vec![
            order(1_000, 1, "tech_name", "Hooks"), order(1_100, 1, "tech_name", "Nets"), order(2_000, 1, "tech_name", "Sails"),
            order(3_000, 2, "card_name", "Crates"), order(3_200, 2, "card_name", "Crates"),
        ];
        (r, vec!["Tree".into(), "Boat".into()])
    }

    const PLAIN: [u32; 4] = [0, 5, 1, 5];

    /// A completed technology in a listing of player 1.
    fn listed(id: u32, seconds: f32, cost: f32, ones: &[usize]) -> Vec<u32> {
        let mut v = vec![0; 117];
        (v[0], v[1], v[2], v[3]) = (id, seconds.to_bits(), 100, cost.to_bits());
        ones.iter().for_each(|i| v[i + 1] ^= 1);
        v
    }

    fn done(mut r: ReplayData, units: &[String], frames: &[(u32, u32)]) -> Vec<Option<u64>> {
        r.tech_checksums = (0..200).map(|i| (i * 10, crc(&PLAIN))).chain(frames.iter().copied()).collect();
        mark_done(&mut r, units);
        r.actions.iter().map(|a| a.details.get("done_ms").and_then(|v| v.as_u64())).collect()
    }

    const BOAT: [u32; 7] = [1, 1, 6, 1, 6, 1, 0x21];

    #[test]
    fn look_alikes_need_the_next_frame() {
        let (r, units) = game();
        let same = crc(&[&PLAIN[..], &BOAT].concat());
        assert_eq!(done(r.clone(), &units, &[(31_000, same)]), [None; 5]);
        let next = crc(&[&PLAIN[..], &listed(1, 30.0, 100.0, &[3, 4, 6, 8, 9, 15, 18, 23])].concat());
        assert_eq!(done(r, &units, &[(31_000, same), (31_020, next)]), [Some(31_000), None, None, None, None]);
    }

    #[test]
    fn a_technology_mentioned_for_the_first_time_gets_an_entry() {
        let (mut r, units) = game();
        let mut entry = vec![0; 115];
        (entry[0], entry[1]) = (3, 3);
        [9, 15, 14].iter().for_each(|i| entry[i - 1] = 1);
        let sum = crc(&[&PLAIN[..], &[1, 1, 5, 8], &entry, &[1, LABEL, 1, 3, 5, NONE, 0x28]].concat());
        assert_eq!(done(r.clone(), &units, &[(22_010, sum)])[2], Some(22_010));
        r.starting_state.players = vec![crate::types::StartingPlayer { slot_id: 1, changed_techs: vec![3], ..Default::default() }];
        let sum = crc(&[&PLAIN[..], &[1, 1, 5, 8, 1, LABEL, 1, 3, 5, NONE, 0x28]].concat());
        assert_eq!(done(r, &units, &[(22_010, sum)])[2], Some(22_010));
    }

    #[test]
    fn the_size_of_an_unknown_build_is_found() {
        let (mut r, units) = game();
        r.build_number = "386757".into();
        let sum = crc(&[&[1, 1, 6, 2, 6, NONE, 0x22], &PLAIN[..], &listed(4, 40.0, 1.0, &[3, 4, 6, 8, 9, 15, 18, 21])].concat());
        assert_eq!(done(r, &units, &[(43_010, sum)])[3], Some(43_010));
    }

    #[test]
    fn a_shipment_goes_to_the_order_that_fits() {
        let (r, units) = game();
        let sum = crc(&[&[1, 1, 6, 2, 6, NONE, 0x22], &PLAIN[..], &listed(4, 40.0, 1.0, &[3, 4, 6, 8, 9, 15, 18, 21])].concat());
        assert_eq!(done(r.clone(), &units, &[(43_010, sum)]), [None, None, None, Some(43_010), None]);
        assert_eq!(done(r.clone(), &units, &[(43_010, sum ^ 1)]), [None; 5]);
        assert_eq!(done(r, &units, &[(9_000, sum)]), [None; 5]); // too soon
    }

    #[test]
    fn shifting_back_undoes_shifting() {
        let shift = Shift::new();
        for n in [0, 1, 7, 116, 5_000] {
            let forward = shift.forward(0x1234_5678, n);
            assert_eq!(forward, (0..n).fold(0x1234_5678, |s, _| add(s, 0)));
            assert_eq!(shift.back(forward, n), 0x1234_5678);
        }
    }
}
