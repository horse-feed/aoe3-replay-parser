//! Reads the game's own data files, which every replay contains.
//!
//! They are the files of the build the game was played on, so names and card positions that
//! change between builds come from here. Each is a binary XML document ("XMB"): "X1", u32
//! length, "XR", u32 4, u32 8, then the element names, the attribute names and the root node.

use serde::{Deserialize, Serialize};
use crate::tech_checksum::{TechTree, TreeEffect, TreeTech};
use std::collections::HashMap;

type Text<'a> = &'a [u8];

struct Node<'a> {
    name: u32,
    text: Text<'a>,
    attributes: Vec<(u32, Text<'a>)>,
    children: Vec<Node<'a>>,
}

struct Document<'a> {
    elements: Vec<String>,
    attributes: Vec<String>,
    root: Node<'a>,
}

fn decode(text: Text) -> String {
    char::decode_utf16(text.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]))).map(|c| c.unwrap_or('\u{fffd}')).collect()
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let bytes = self.data.get(self.pos..self.pos.checked_add(n)?)?;
        self.pos += n;
        Some(bytes)
    }

    fn number(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn text(&mut self) -> Option<Text<'a>> {
        let characters = self.number()? as usize;
        self.take(characters.checked_mul(2)?)
    }

    fn names(&mut self) -> Option<Vec<String>> {
        (0..self.number()?).map(|_| self.text().map(decode)).collect()
    }

    fn node(&mut self, depth: usize) -> Option<Node<'a>> {
        if depth > 64 || self.take(2)? != b"XN" {
            return None;
        }
        self.take(4)?; // length
        let (text, name) = (self.text()?, self.number()?);
        self.take(4)?; // line in the original file
        let attributes = (0..self.number()?).map(|_| Some((self.number()?, self.text()?))).collect::<Option<_>>()?;
        let children = (0..self.number()?).map(|_| self.node(depth + 1)).collect::<Option<_>>()?;
        Some(Node { name, text, attributes, children })
    }
}

impl<'a> Document<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        let mut c = Cursor { data, pos: 16 };
        Some(Document { elements: c.names()?, attributes: c.names()?, root: c.node(0)? })
    }

    fn name(&self, node: &Node) -> &str {
        self.elements.get(node.name as usize).map_or("", |s| s)
    }

    fn children<'n>(&'n self, node: &'n Node<'a>, name: &'n str) -> impl Iterator<Item = &'n Node<'a>> {
        node.children.iter().filter(move |n| self.name(n).eq_ignore_ascii_case(name))
    }

    fn text(&self, node: &Node<'a>, child: &str) -> Option<String> {
        self.children(node, child).next().map(|n| decode(n.text).trim().to_string())
    }

    fn attribute(&self, node: &Node, name: &str) -> Option<String> {
        node.attributes.iter().find(|(key, _)| self.attributes.get(*key as usize).is_some_and(|a| a.eq_ignore_ascii_case(name))).map(|(_, v)| decode(v))
    }

    /// Every node of this name, at any depth.
    fn all<'n>(&'n self, node: &'n Node<'a>, name: &str, found: &mut Vec<&'n Node<'a>>) {
        if self.name(node).eq_ignore_ascii_case(name) {
            found.push(node);
        }
        node.children.iter().for_each(|n| self.all(n, name, found));
    }
}

/// A card of a home city.
/// Units that a building makes without having them among those it can train.
const SPAWNS: [(&str, &str); 2] = [("CommunityPlaza", "xpWarrior"), ("Factory", "Cannon")];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    /// Place in the order that shipment commands count in: by age, then as in the file.
    pub rank: u32,
    /// 0 to 4.
    pub age: u32,
    /// The number on the card, else 0.
    pub amount: u32,
    /// How often it can be sent, -1 without limit.
    pub limit: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct HomeCity {
    /// By name in lower case.
    cards: HashMap<String, Card>,
    /// (nation, or "" for all others; cards) that take the place of the deck.
    revolt_decks: Vec<(String, Vec<String>)>,
}

/// What matters here about a technology that changes the age, the nation or the home city.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Technology {
    /// Ages it reaches, 2 to 5. Going back from a Mexican revolution reaches two at once.
    pub ages: Vec<u32>,
    /// The nation a revolution leads to; "-" goes back to the usual deck.
    pub nation: Option<String>,
    pub research_ms: u32,
    /// Home city cards it adds, in order.
    pub adds_cards: Vec<String>,
}

/// What matters here about a unit or building.
#[derive(Debug, Clone, Default)]
pub struct UnitData {
    pub name: String,
    pub train_seconds: f32,
    /// How many of a building a player can have, before cards and ages change it.
    pub build_limit: Option<u32>,
    /// Whether it stands on something: a mine, a settlement, a trade route.
    pub needs_socket: bool,
    pub moves: bool,
    /// Half its size in x and z.
    pub radius: [f32; 2],
    /// Units it can make.
    pub trains: Vec<String>,
    /// Seconds one villager needs to build it.
    pub build_points: f32,
    /// The same if it is built without its cost, by an Italian architect.
    pub free_build_points: Option<f32>,
    /// Whether the game levels the ground under it.
    pub levels_ground: bool,
    /// Villagers, ships and wagons are trained one at a time.
    pub alone: bool,
    /// How many are trained at once, if that is not 5.
    pub batch: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameFiles {
    /// (ability, the unit it belongs to); the position is the id in the replay.
    pub abilities: Vec<(String, String)>,
    pub powers: Vec<String>,
    pub unit_commands: Vec<String>,
    /// Internal names, natives included. Ids count from 1.
    civs: Vec<String>,
    home_cities: HashMap<u32, HomeCity>,
    technologies: HashMap<String, Technology>,
    /// Milliseconds each technology takes to research, without any bonus.
    #[serde(default)]
    research_ms: HashMap<String, u32>,
    /// Cards that a technology adds, by name in lower case.
    added_cards: HashMap<String, Card>,
    /// All units and buildings; the position is the id. For the checksums.
    #[serde(skip)]
    pub units: Vec<UnitData>,
    /// Units that a technology or card brings, in the order of the file: (unit, number).
    #[serde(skip)]
    card_units: HashMap<String, Vec<(String, u32)>>,
    /// What an army that is trained as one consists of: (unit, number) in order.
    #[serde(skip)]
    pub armies: HashMap<String, Vec<(String, u32)>>,
    /// (Civ, unit) for units that a civ trains only in blocks of this size.
    #[serde(skip)]
    pub blocks: HashMap<(String, String), u32>,
    /// The whole tech tree, for the checksums.
    #[serde(skip)]
    pub tech_tree: TechTree,
}

impl GameFiles {
    pub fn read(data: &[u8]) -> Self {
        let mut files = GameFiles::default();
        let mut homes: HashMap<String, HomeCity> = HashMap::new();
        // (Building, unit) for what technologies let a building train.
        let mut added_units: Vec<(String, String)> = Vec::new();
        let mut from = 0;
        while let Some(at) = memchr::memmem::find(&data[from..], b"XR\x04\0\0\0\x08\0\0\0").map(|i| i + from) {
            from = at + 10;
            let Some(start) = at.checked_sub(6).filter(|&s| &data[s..s + 2] == b"X1") else { continue };
            let length = u32::from_le_bytes(data[start + 2..start + 6].try_into().unwrap()) as usize;
            let Some(bytes) = data.get(start..start.saturating_add(6).saturating_add(length)) else { continue };
            // Most documents are of no use here; the first element name tells what one is.
            let mut names = Cursor { data: bytes, pos: 20 };
            let Some(kind) = names.text().filter(|t| t.len() < 80).map(decode) else { continue };
            if !matches!(kind.as_str(), "abilities" | "powers" | "protounitcommands" | "civs" | "homecity" | "techtree" | "proto") {
                continue;
            }
            let Some(doc) = Document::read(bytes) else { continue };
            from = start + 6 + length;
            match kind.as_str() {
                "abilities" => for unit in &doc.root.children {
                    files.abilities.extend(doc.children(unit, "ability").map(|a| (decode(a.text).trim().to_string(), doc.name(unit).to_string())));
                },
                "powers" => files.powers = doc.children(&doc.root, "power").map(|p| doc.attribute(p, "name").unwrap_or_default()).collect(),
                "protounitcommands" => files.unit_commands = doc.children(&doc.root, "protounitcommand").map(|p| doc.text(p, "name").unwrap_or_default()).collect(),
                "civs" => {
                    files.civs = doc.children(&doc.root, "civ").map(|c| doc.text(c, "name").unwrap_or_default()).collect();
                    let mut blocks = Vec::new();
                    doc.all(&doc.root, "multipleblocktrain", &mut blocks);
                    for b in blocks {
                        let list = |group: &str, key: &str| -> Vec<String> {
                            doc.children(b, group).flat_map(|g| doc.children(g, key)).map(|n| decode(n.text).trim().to_string()).collect()
                        };
                        let (Some(army), counts) = (doc.text(b, "multipleblockunit"), list("unitcounts", "count")) else { continue };
                        let made = list("units", "unit").into_iter().zip(counts.iter().filter_map(|c| c.parse().ok())).collect();
                        files.armies.entry(army).or_insert(made);
                    }
                    for civ in doc.children(&doc.root, "civ") {
                        let Some(name) = doc.text(civ, "name") else { continue };
                        for b in doc.children(civ, "blocktrain") {
                            if let (Some(unit), Some(n)) = (doc.text(b, "unit"), doc.text(b, "count").and_then(|c| c.parse().ok())) {
                                files.blocks.insert((name.clone(), unit), n);
                            }
                        }
                    }
                    files.tech_tree.age_techs = doc.children(&doc.root, "civ").map(|c| {
                        doc.children(c, "agetech").filter_map(|a| Some((doc.text(a, "age")?, doc.text(a, "tech")?))).collect()
                    }).collect();
                }
                "proto" => files.units = unit_data(&doc),
                "homecity" => if let Some(civ) = doc.text(&doc.root, "civ") {
                    homes.insert(civ.to_ascii_lowercase(), home_city(&doc));
                },
                _ => {
                    (files.technologies, files.added_cards) = technologies(&doc);
                    files.tech_tree.techs = tech_tree(&doc);
                    files.card_units = card_units(&doc);
                    added_units = doc.children(&doc.root, "tech").flat_map(|t| doc.children(t, "effects")).flat_map(|e| doc.children(e, "effect"))
                        .filter(|e| doc.attribute(e, "type").as_deref() == Some("CommandAdd"))
                        .filter_map(|e| Some((e, doc.attribute(e, "proto")?)))
                        .flat_map(|(e, unit)| doc.children(e, "target").map(move |t| (decode(t.text).trim().to_string(), unit.clone())).collect::<Vec<_>>()).collect();
                    files.research_ms = doc.children(&doc.root, "tech").filter_map(|t| {
                        Some((doc.attribute(t, "name")?, (doc.text(t, "researchpoints")?.parse::<f64>().ok()? * 1000.0) as u32))
                    }).filter(|t| t.1 > 0).collect();
                }
            }
        }
        added_units.extend(SPAWNS.map(|(b, u)| (b.to_string(), u.to_string())));
        for (building, unit) in added_units {
            if let Some(b) = files.units.iter_mut().find(|u| u.name == building).filter(|b| !b.trains.contains(&unit)) {
                b.trains.push(unit);
            }
        }
        for (i, civ) in files.civs.iter().enumerate() {
            if let Some(home) = homes.remove(&civ.to_ascii_lowercase()) {
                files.home_cities.insert(i as u32 + 1, home);
            }
        }
        files
    }

    /// Home cities, technologies and unit commands of build 201696, for the older replays that
    /// contain no files. Most cards kept their place, but not all. The other lists were too
    /// different then. Made by examples/old_game_files.rs.
    pub fn old() -> Self {
        let mut text = String::new();
        let packed = include_bytes!("old_game_files.json.z");
        let read = std::io::Read::read_to_string(&mut flate2::read::ZlibDecoder::new(&packed[..]), &mut text);
        read.ok().and_then(|_| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Drops the lists whose positions meant something else in builds before this one.
    pub fn forget_moved_lists(&mut self) {
        (self.abilities, self.powers, self.civs) = Default::default();
    }

    pub fn card_units(&self, name: &str) -> &[(String, u32)] {
        self.card_units.get(name).map_or(&[], |u| u)
    }

    /// Puts a card that older builds still had back in its place, before the card `before` of the same home city.
    pub fn restore_card(&mut self, name: &str, before: &str) {
        for home in self.home_cities.values_mut() {
            let Some(mut card) = home.cards.get(&before.to_ascii_lowercase()).cloned() else { continue };
            home.cards.values_mut().filter(|c| c.rank >= card.rank).for_each(|c| c.rank += 1);
            (card.amount, card.limit) = (0, 1);
            home.cards.insert(name.to_ascii_lowercase(), card);
        }
    }

    /// Whether all files that names depend on were found.
    pub fn complete(&self) -> bool {
        !(self.abilities.is_empty() || self.powers.is_empty() || self.unit_commands.is_empty() || self.home_cities.is_empty() || self.technologies.is_empty())
    }

    pub fn civ(&self, id: u32) -> Option<&str> {
        self.civs.get((id as usize).checked_sub(1)?).map(String::as_str)
    }

    pub fn card(&self, civ_id: u32, name: &str) -> Option<&Card> {
        self.home_cities.get(&civ_id)?.cards.get(&name.to_ascii_lowercase())
    }

    /// A card that a technology adds during the game, such as those of a federal state.
    pub fn added_card(&self, name: &str) -> Option<&Card> {
        self.added_cards.get(&name.to_ascii_lowercase())
    }

    pub fn technology(&self, name: &str) -> Option<&Technology> {
        self.technologies.get(name)
    }

    pub fn research_ms(&self, technology: &str) -> Option<u32> {
        self.research_ms.get(technology).copied()
    }

    /// The cards a civ has after a revolution to this nation, in the order that shipment commands count in.
    pub fn revolt_deck(&self, civ_id: u32, nation: &str) -> Option<Vec<String>> {
        let decks = &self.home_cities.get(&civ_id)?.revolt_decks;
        let of = |n: &str| decks.iter().find(|d| d.0 == n);
        let mut cards = of(nation).or_else(|| of(""))?.1.clone();
        cards.sort_by_key(|c| self.card(civ_id, c).map_or(u32::MAX, |c| c.rank));
        Some(cards)
    }
}

fn home_city(doc: &Document) -> HomeCity {
    let mut found = Vec::new();
    doc.all(&doc.root, "card", &mut found);
    // Cards of a revolution are only a name; the others have elements of their own.
    let mut cards: Vec<(String, Card)> = found.iter().filter_map(|n| {
        let number = |key: &str| doc.text(n, key).and_then(|t| t.parse::<f64>().ok());
        Some((doc.text(n, "name")?.to_ascii_lowercase(), Card {
            rank: 0, age: number("age").unwrap_or(0.0) as u32, amount: number("displayunitcount").unwrap_or(0.0) as u32, limit: number("maxcount").unwrap_or(1.0) as i32,
        }))
    }).collect();
    cards.sort_by_key(|c| c.1.age); // stable
    for (i, card) in cards.iter_mut().enumerate() {
        card.1.rank = i as u32;
    }
    let mut decks = Vec::new();
    doc.all(&doc.root, "revoltdeck", &mut decks);
    HomeCity {
        cards: cards.into_iter().collect(),
        revolt_decks: decks.iter().map(|d| {
            let mut names = Vec::new();
            doc.all(d, "card", &mut names);
            (doc.attribute(d, "civ").unwrap_or_default(), names.iter().map(|c| decode(c.text).trim().to_string()).collect())
        }).collect(),
    }
}

fn technologies(doc: &Document) -> (HashMap<String, Technology>, HashMap<String, Card>) {
    let mut added = HashMap::new();
    let mut starts: Vec<(String, String)> = Vec::new();
    let mut found: HashMap<String, Technology> = doc.children(&doc.root, "tech").filter_map(|tech| {
        let flag = |name: &str| doc.children(tech, "flag").any(|f| decode(f.text) == name);
        let effects = || doc.children(tech, "effects").flat_map(|e| doc.children(e, "effect"));
        let back = flag("DERevertRevolution");
        let nation = if back { Some("-".into()) } else { doc.text(tech, "revolutionciv").or_else(|| flag("RevoltTech").then(String::new)) };
        let mut adds_cards = Vec::new();
        for e in effects().filter(|e| doc.attribute(e, "type").as_deref() == Some("AddHomeCityCard")) {
            let number = |key: &str| doc.attribute(e, key).and_then(|t| t.parse::<i32>().ok());
            let name = doc.attribute(e, "tech")?;
            added.insert(name.to_ascii_lowercase(), Card {
                rank: 0, age: number("ageprereq").unwrap_or(0) as u32, amount: number("unitcount").unwrap_or(0) as u32, limit: number("maxcount").unwrap_or(1),
            });
            adds_cards.push(name);
        }
        let ages: Vec<u32> = effects().filter(|e| doc.attribute(e, "type").as_deref() == Some("SetAge"))
            .filter_map(|e| decode(e.text).trim().strip_prefix("Age")?.parse::<u32>().ok()).filter(|age| (1..5).contains(age)).map(|age| age + 1).collect();
        for e in effects().filter(|e| doc.attribute(e, "type").as_deref() == Some("TechStatus") && doc.attribute(e, "status").is_some_and(|s| s.eq_ignore_ascii_case("active"))) {
            starts.push((doc.attribute(tech, "name")?, decode(e.text)));
        }
        if ages.is_empty() && nation.is_none() && adds_cards.is_empty() {
            return None;
        }
        let seconds = doc.text(tech, "researchpoints").and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
        Some((doc.attribute(tech, "name")?, Technology { ages, nation, research_ms: (seconds * 1000.0) as u32, adds_cards }))
    }).collect();
    // The French card "Napoleonic Era" starts a revolution by itself.
    for (name, started) in starts {
        if let Some(nation) = found.get(&started).and_then(|t| t.nation.clone()).filter(|_| !found.contains_key(&name)) {
            found.insert(name, Technology { nation: Some(nation), ..Default::default() });
        }
    }
    (found, added)
}

fn unit_data(doc: &Document) -> Vec<UnitData> {
    doc.children(&doc.root, "unit").map(|u| {
        // The largest building measures 10.
        let value = |key: &str, most: f32| doc.text(u, key).and_then(|t| t.parse::<f32>().ok()).map_or(0.0, |v| v.max(0.0).min(most));
        UnitData {
            name: doc.attribute(u, "name").unwrap_or_default(),
            train_seconds: value("trainpoints", 10_000.0),
            build_limit: doc.text(u, "buildlimit").and_then(|t| t.parse().ok()),
            needs_socket: doc.text(u, "socketunittype").is_some(),
            moves: value("maxvelocity", 1.0) > 0.0,
            radius: [value("obstructionradiusx", 30.0), value("obstructionradiusz", 30.0)],
            trains: doc.children(u, "train").map(|t| decode(t.text).trim().to_string()).collect(),
            build_points: value("buildpoints", 10_000.0),
            free_build_points: doc.text(u, "freebuildpoints").and_then(|t| t.trim().parse().ok()),
            levels_ground: doc.children(u, "flag").any(|f| decode(f.text).trim().eq_ignore_ascii_case("FlattenGround")),
            alone: doc.children(u, "unittype").any(|t| ["AbstractVillager", "Ship", "AbstractWagon"].contains(&decode(t.text).trim())),
            batch: doc.text(u, "trainbatchsize").and_then(|t| t.parse().ok()),
        }
    }).collect()
}

fn card_units(doc: &Document) -> HashMap<String, Vec<(String, u32)>> {
    doc.children(&doc.root, "tech").filter_map(|tech| {
        let units: Vec<_> = doc.children(tech, "effects").flat_map(|e| doc.children(e, "effect"))
            .filter(|e| doc.attribute(e, "subtype").is_some_and(|s| s.starts_with("FreeHomeCityUnit")))
            .filter_map(|e| Some((doc.attribute(e, "unittype")?, doc.attribute(e, "amount")?.parse::<f32>().ok()? as u32)))
            .filter(|u| u.1 > 0).collect();
        (!units.is_empty()).then(|| Some((doc.attribute(tech, "name")?, units)))?
    }).collect()
}

fn tech_tree(doc: &Document) -> Vec<TreeTech> {
    doc.children(&doc.root, "tech").map(|tech| TreeTech {
        name: doc.attribute(tech, "name").unwrap_or_default(),
        research_points: doc.text(tech, "researchpoints").and_then(|t| t.parse().ok()).unwrap_or(0.0),
        cost: doc.children(tech, "cost").filter_map(|c| decode(c.text).trim().parse::<f64>().ok()).fold(0.0, |a, b| a + b) as f32,
        flags: doc.children(tech, "flag").map(|f| decode(f.text).trim().to_string()).collect(),
        effects: doc.children(tech, "effects").flat_map(|e| doc.children(e, "effect")).map(|e| {
            let target = doc.children(e, "target").next();
            let is = |key: &str| doc.attribute(e, key).unwrap_or_default();
            TreeEffect {
                kind: is("type"),
                target_kind: target.and_then(|t| doc.attribute(t, "type")).unwrap_or_default(),
                target: decode(target.map_or(e.text, |t| t.text)).trim().to_string(),
                status: is("status").to_ascii_lowercase(),
                tech: is("tech"),
                required_tech: is("reqtech"),
                all_actions: is("allactions") == "1",
                new_name: doc.attribute(e, "newname").is_some(),
            }
        }).collect(),
    }).collect()
}
