//! The world as it was when recording started: every object, and what each
//! treasure gives. Chunks are a two-letter tag, a u32 size, then the body.

use crate::binary::{search, Reader};
use crate::error::{ParseError, Result};
use crate::types::{Deck, Player, StartObject, StartingPlayer, StartingState, StartingTech, Stockpile, Terrain, TradeRoute, Treasure};
use std::collections::HashMap;

struct CatalogueEntry {
    name: String,
    kind: &'static str,
    resource: Option<&'static str>,
    amount: f64,
    proto_id: u32,
}

pub fn parse_starting_state(
    data: &[u8], protos: &HashMap<u32, String>, techs: &HashMap<u32, String>,
) -> Result<StartingState> {
    let proto = |id: u32| protos.get(&id).cloned().unwrap_or_else(|| format!("proto_{id}"));
    let (objects, end) = parse_objects(data, &proto)?;
    let treasures = parse_treasures(data, end, &objects, &proto)?;
    let terrain = parse_terrain(data)?;
    let mut players = parse_players(data)?;
    parse_techs(data, techs, &mut players)?;
    Ok(StartingState {
        size_x: terrain.tile_size * terrain.tiles_x as f64,
        size_z: terrain.tile_size * terrain.tiles_z as f64,
        players, terrain, objects, treasures,
        trade_routes: parse_trade_routes(data, end)?,
    })
}

/// Reads the chunk header at the reader and returns where its body ends.
fn open_chunk(r: &mut Reader, tag: &[u8; 2]) -> Result<usize> {
    let at = r.pos();
    let found = [r.read_byte()?, r.read_byte()?];
    let size = r.read_u32()? as usize;
    if &found != tag || size > r.remaining() {
        return Err(ParseError::Parse(format!("no {} chunk at {at}", String::from_utf8_lossy(tag))));
    }
    Ok(r.pos() + size)
}

/// Player blocks (`BP`) hold parts `P1` (slot), `P3` (age and population) and
/// `P6` (resources) among others.
fn parse_players(data: &[u8]) -> Result<Vec<StartingPlayer>> {
    let mut players = Vec::new();
    let mut from = 0;
    while let Some(at) = search(data, b"BP", from) {
        from = at + 2;
        let mut r = Reader::from_offset(data, at);
        let Ok(end) = open_chunk(&mut r, b"BP") else { continue };
        r.skip(4)?;
        let Ok(p1_end) = open_chunk(&mut r, b"P1") else { continue };
        let slot_id = r.read_u32()?;
        // Parts follow each other with a few bytes between some of them.
        let mut part_end = p1_end;
        let mut player = StartingPlayer { slot_id, ..Default::default() };
        let mut found = 0;
        for tag in [b"P2", b"P3", b"P4", b"P5", b"P6", b"P7", b"P8", b"P9"] {
            let start = search(&data[..end.min(part_end + 12)], tag, part_end)
                .ok_or_else(|| ParseError::Parse(format!("player {slot_id} has no {}", String::from_utf8_lossy(tag))))?;
            let mut p = Reader::from_offset(data, start);
            part_end = open_chunk(&mut p, tag)?;
            if tag == b"P3" {
                let later = p.read_u32()? == 1;
                player.age = p.read_u32()?;
                p.skip(8)?;
                // Only seen in a game resumed after age 1.
                if later {
                    p.skip(4)?;
                }
                player.population = p.read_u32()?;
                player.population_cap = p.read_u32()?;
                found += 1;
            } else if tag == b"P6" {
                // A counted list of other u32 comes first: 5 values up to build 136097,
                // 6 in 149565 to 187932, 7 from 192285 on.
                p.skip(76)?;
                let others = p.read_u32()? as usize;
                p.skip(others.saturating_mul(4))?;
                player.resources = read_stockpile(&mut p)?
                    .ok_or_else(|| ParseError::Parse(format!("player {slot_id} has no resource list")))?;
                found += 1;
            } else if tag == b"P4" {
                player.card_lists = card_lists(&data[p.pos()..part_end]);
            } else if tag == b"P7" {
                p.skip(119)?;
                player.handicap = round(p.read_f32()?);
            } else if tag == b"P9" {
                player.last_shipment_xp = round(p.read_f32()?);
                player.next_shipment_xp = round(p.read_f32()?);
            }
        }
        if found == 2 && slot_id != 0 {
            players.push(player);
        }
        from = end;
    }
    Ok(players)
}

/// The home city part lists every stored deck as consecutive `cd` chunks (u32
/// version, u32 card tech id, ...). A deck in play is listed once more after them.
/// Card ids are sorted within each list.
fn card_lists(home_city: &[u8]) -> Vec<Vec<u32>> {
    let mut lists: Vec<Vec<u32>> = Vec::new();
    let mut from = 0;
    let mut last_end = None;
    while let Some(at) = search(home_city, b"cd", from) {
        from = at + 2;
        let mut r = Reader::from_offset(home_city, at);
        let Ok(end) = open_chunk(&mut r, b"cd") else { continue };
        if !(40..400).contains(&(end - r.pos())) || r.skip(4).is_err() {
            continue;
        }
        let Ok(card) = r.read_u32() else { continue };
        if last_end != Some(at) {
            lists.push(Vec::new());
        }
        if let Some(list) = lists.last_mut() {
            list.push(card);
        }
        last_end = Some(end);
        from = end;
    }
    lists.iter_mut().for_each(|l| l.sort_unstable());
    lists
}

/// Players may store the same deck twice, so the one in play is the list that
/// appears more often than the player has stored it.
pub fn find_decks_in_play(starting: &mut [StartingPlayer], players: &[Player]) {
    for p in starting {
        let Some(player) = players.iter().find(|q| q.slot_id == p.slot_id) else { continue };
        p.deck_in_play = player.decks.iter().find_map(|deck| {
            let sorted = |d: &Deck| { let mut ids = d.tech_ids.clone(); ids.sort_unstable(); ids };
            let cards = sorted(deck);
            let stored = player.decks.iter().filter(|d| sorted(d) == cards).count();
            let listed = p.card_lists.iter().filter(|l| **l == cards).count();
            (listed > stored).then(|| deck.tech_ids.clone())
        });
    }
}

/// u32 count, then that many f32 in the game's resource order; the fourth and fifth are
/// not used here. The ninth, influence, is missing up to build 161253 and there from
/// 169326 on. None if the count is another one.
fn read_stockpile(r: &mut Reader) -> Result<Option<Stockpile>> {
    let count = r.read_u32()? as usize;
    if count != 8 && count != 9 {
        return Ok(None);
    }
    let mut v = [0.0; 9];
    for amount in v[..count].iter_mut() {
        *amount = round(r.read_f32()?);
    }
    Ok(Some(Stockpile { coin: v[0], wood: v[1], food: v[2], xp: v[5], shipments: v[6], export: v[7], influence: v[8] }))
}

const TECH_AVAILABLE: u32 = 0x01;
const TECH_RESEARCHED: u32 = 0x02;

/// The third `TM` chunk: u32 tech count, 21 bytes, then per player (nature
/// first) the count again and one slot per tech.
fn parse_techs(data: &[u8], names: &HashMap<u32, String>, players: &mut [StartingPlayer]) -> Result<()> {
    let count = names.len() as u32;
    let mut from = 0;
    let (mut r, end) = loop {
        let at = search(data, b"TM", from).ok_or_else(|| ParseError::Parse("no tech state".into()))?;
        from = at + 2;
        let mut r = Reader::from_offset(data, at);
        let Ok(end) = open_chunk(&mut r, b"TM") else { continue };
        if end - r.pos() > 25 && r.read_u32()? == count && r.read_u32()? == 16 {
            break (r, end);
        }
    };
    r.skip(17)?;
    // An entry ends with 34 bytes, 33 up to build 152776. Nothing in it says which, but
    // with the wrong size the next entry does not start where it should.
    let start = r.pos();
    read_techs(&mut r, end, 34, count, names, players).or_else(|e| {
        r.set_pos(start);
        read_techs(&mut r, end, 33, count, names, players).map_err(|_| e)
    })
}

fn read_techs(
    r: &mut Reader, end: usize, tail: usize, count: u32, names: &HashMap<u32, String>, players: &mut [StartingPlayer],
) -> Result<()> {
    let last_slot = players.iter().map(|p| p.slot_id).max().unwrap_or(0);
    for slot in 0..=last_slot {
        if r.read_u32()? != count {
            return Err(ParseError::Parse(format!("tech state of player {slot} does not start where expected")));
        }
        let mut techs = Vec::new();
        let mut changed = Vec::new();
        for id in 0..count {
            if r.read_byte()? == 0 {
                continue; // unchanged from the game's tech tree
            }
            if r.read_u32()? != id {
                return Err(ParseError::Parse(format!("tech state of player {slot} lost at tech {id}")));
            }
            changed.push(id);
            let version = r.read_u32()?;
            if version >= 9 {
                open_chunk(r, b"TN")?;
            }
            if version >= 8 {
                r.skip(1)?;
                let effects_end = open_chunk(r, b"EM")?;
                r.set_pos(effects_end);
            }
            // u32 size of what comes before the costs: the flags and one to three more u32.
            let costs = r.read_u32()? as usize;
            let costs = r.pos().saturating_add(costs);
            let flags = r.read_u32()?;
            r.set_pos(costs);
            let cost = read_stockpile(r)?
                .ok_or_else(|| ParseError::Parse(format!("tech {id} of player {slot} has no cost list")))?;
            r.skip(tail)?;
            if flags & (TECH_AVAILABLE | TECH_RESEARCHED) != 0 {
                techs.push(StartingTech {
                    id, cost,
                    name: names.get(&id).cloned().unwrap_or_default(),
                    researched: flags & TECH_RESEARCHED != 0,
                });
            }
        }
        if let Some(player) = players.iter_mut().find(|p| p.slot_id == slot) {
            player.techs = techs;
            player.changed_techs = changed;
        }
        if r.pos() > end {
            return Err(ParseError::Parse("tech state runs past its chunk".into()));
        }
        // Buildings with techs of their own: u32 count, then u8, u32 building id
        // and a counted list of tech ids. One byte separates the players.
        for _ in 0..r.read_u32()? {
            r.skip(5)?;
            let listed = r.read_u32()? as usize;
            r.skip(4 * listed)?;
        }
        if slot < last_slot {
            r.skip(1)?;
        }
    }
    Ok(())
}

/// `TN` > `T3`: terrain names in groups, the tile grid, then the grids.
fn parse_terrain(data: &[u8]) -> Result<Terrain> {
    let mut from = 0;
    let mut r = loop {
        let at = search(data, b"TN", from).ok_or_else(|| ParseError::Parse("no terrain".into()))?;
        from = at + 2;
        let mut r = Reader::from_offset(data, at);
        if open_chunk(&mut r, b"TN").is_err() || r.skip(1).is_err() || open_chunk(&mut r, b"T3").is_err() {
            continue;
        }
        break r;
    };
    r.skip(4)?;
    let names_end = open_chunk(&mut r, b"TT")?;
    r.skip(4)?;
    let mut terrain_names = Vec::new();
    let mut group_start = Vec::new();
    for _ in 0..r.read_u32()? {
        r.read_string()?;
        group_start.push(terrain_names.len());
        for _ in 0..r.read_u32()? {
            terrain_names.push(r.read_string()?.unwrap_or_default());
        }
    }
    if r.pos() != names_end {
        return Err(ParseError::Parse("terrain names end in the wrong place".into()));
    }
    let (tiles_x, tiles_z) = (r.read_u32()?, r.read_u32()?);
    let tile_size = round(r.read_f32()?);
    r.skip(4)?;
    let tiles = tiles_x as usize * tiles_z as usize;

    let bytes = |r: &mut Reader, tag: &[u8; 2], width: usize| -> Result<Vec<u8>> {
        let end = open_chunk(r, tag)?;
        let count = r.read_u32()? as usize;
        if count != tiles || end - r.pos() != tiles * width {
            return Err(ParseError::Parse(format!("{} is not one value per tile", String::from_utf8_lossy(tag))));
        }
        let grid = data[r.pos()..end].to_vec();
        r.set_pos(end);
        Ok(grid)
    };
    let groups = bytes(&mut r, b"TT", 1)?;
    let kinds = bytes(&mut r, b"TS", 2)?;
    let terrain = groups.iter().zip(kinds.chunks_exact(2)).map(|(&g, k)| {
        let kind = u16::from_le_bytes([k[0], k[1]]) as usize;
        group_start.get(g as usize).map(|s| s + kind).filter(|&i| i < terrain_names.len())
            .map(|i| i as u16)
            .ok_or_else(|| ParseError::Parse("unknown terrain type".into()))
    }).collect::<Result<Vec<u16>>>()?;

    let next = open_chunk(&mut r, b"WC")?;
    r.set_pos(next);
    let next = open_chunk(&mut r, b"WI")?;
    r.skip(4)?;
    let mut water_names = Vec::new();
    for _ in 0..r.read_u32()? {
        water_names.push(r.read_string()?.unwrap_or_default());
    }
    r.set_pos(next);
    let water = bytes(&mut r, b"WT", 1)?.iter().map(|&w| if w == 0xFF { -1 } else { w as i16 }).collect();

    let corners = r.read_u32()? as usize;
    if corners != (tiles_x as usize + 1) * (tiles_z as usize + 1) {
        return Err(ParseError::Parse("heights do not cover the map".into()));
    }
    let exact_heights = (0..corners).map(|_| r.read_f32()).collect::<Result<Vec<_>>>()?;
    let heights = exact_heights.iter().map(|&h| round(h) as f32).collect();
    Ok(Terrain { tile_size, tiles_x, tiles_z, terrain_names, terrain, water_names, water, heights, exact_heights })
}

/// `Z1`: u32 slot count, then per slot u8 used and, if used, u32 id, an `H1`
/// chunk and 9 bytes.
fn parse_objects(data: &[u8], proto: &dyn Fn(u32) -> String) -> Result<(Vec<StartObject>, usize)> {
    let mut from = 0;
    let (mut r, end) = loop {
        let at = search(data, b"Z1", from).ok_or_else(|| ParseError::Parse("no object list".into()))?;
        from = at + 2;
        let mut r = Reader::from_offset(data, at);
        let Ok(end) = open_chunk(&mut r, b"Z1") else { continue };
        // The first used slot follows the count and any empty slots.
        let body = &data[r.pos()..end.min(r.pos() + 64)];
        if body.len() > 16 && body[4..].windows(2).any(|w| w == b"H1") {
            break (r, end);
        }
    };
    let slots = r.read_u32()?;
    let mut objects = Vec::new();
    for _ in 0..slots {
        if r.read_byte()? == 0 {
            continue;
        }
        r.skip(4)?;
        let next = open_chunk(&mut r, b"H1")?;
        let after_entity = open_chunk(&mut r, b"EN")?;
        let id = r.read_u32()?;
        r.skip(4)?;
        let owner = r.read_u32()?;
        r.skip(16)?;
        let (x, y, z) = (r.read_f32()?, r.read_f32()?, r.read_f32()?);
        // The unit part starts within a few bytes of the entity part.
        let unit = search(&data[..next.min(after_entity + 16)], b"UN", after_entity)
            .ok_or_else(|| ParseError::Parse(format!("object {id} has no unit part")))?;
        let mut u = Reader::from_offset(data, unit);
        let name_end = open_chunk(&mut u, b"UN")?;
        u.set_pos(name_end);
        let proto_id = u.read_u32()?;
        objects.push(StartObject {
            id, owner, proto_id, name: proto(proto_id),
            x: round(x), y: round(y), z: round(z), position: [x, y, z],
        });
        r.set_pos(next);
        if r.read_byte()? != 0 {
            r.skip(8)?;
        }
    }
    Ok((objects, end))
}

/// After the objects: the catalogue of all treasures in the game (`Nu` chunks),
/// then the ones on this map: u32 count, and per treasure a u32 catalogue
/// number and an `Ny` chunk.
fn parse_treasures(
    data: &[u8], from: usize, objects: &[StartObject], proto: &dyn Fn(u32) -> String,
) -> Result<Vec<Treasure>> {
    let Some(first) = search(data, b"Ny", from).filter(|&at| at >= from + 8) else { return Ok(Vec::new()) };
    let catalogue = parse_catalogue(&data[..first], from);
    let by_id: HashMap<u32, &StartObject> = objects.iter().map(|o| (o.id, o)).collect();

    let mut r = Reader::from_offset(data, first - 8);
    let count = r.read_u32()?;
    let mut treasures = Vec::new();
    for _ in 0..count {
        let number = r.read_u32()?;
        let end = open_chunk(&mut r, b"Ny")?;
        r.skip(8)?;
        let id = r.read_u32()?;
        r.skip(16)?;
        let guards = r.read_u32()?;
        let mut guardians = Vec::new();
        for _ in 0..guards {
            let next = open_chunk(&mut r, b"k2")?;
            r.skip(4)?;
            guardians.push(r.read_u32()?);
            r.set_pos(next);
        }
        r.set_pos(end);

        // In a game resumed from a save, collected treasures are still listed.
        let Some(object) = by_id.get(&id) else { continue };
        let Some(entry) = catalogue.get(&number) else {
            return Err(ParseError::Parse(format!("treasure {id} has unknown type {number}")));
        };
        if entry.proto_id != object.proto_id {
            return Err(ParseError::Parse(format!(
                "treasure {id} is a {}, but {} uses a {}", object.name, entry.name, proto(entry.proto_id)
            )));
        }
        treasures.push(Treasure {
            id,
            name: entry.name.clone(),
            object: object.name.clone(),
            reward: entry.kind.into(),
            resource: entry.resource.map(String::from),
            amount: entry.amount,
            guardians: guardians.iter()
                .filter_map(|g| by_id.get(g).map(|o| o.name.clone())).collect(),
            x: object.x,
            z: object.z,
            collected_ms: None,
            collected_by: None,
            contested: false,
        });
    }
    Ok(treasures)
}

fn parse_catalogue(data: &[u8], from: usize) -> HashMap<u32, CatalogueEntry> {
    let mut entries = HashMap::new();
    let mut pos = from;
    while let Some(at) = search(data, b"Nu", pos) {
        pos = at + 2;
        let mut r = Reader::from_offset(data, at);
        let mut read = || -> Result<(u32, CatalogueEntry, usize)> {
            let end = open_chunk(&mut r, b"Nu")?;
            r.skip(4)?;
            open_chunk(&mut r, b"BN")?;
            open_chunk(&mut r, b"BO")?;
            let length = r.read_u32()? as usize;
            let bytes = data.get(r.pos()..r.pos() + length)
                .ok_or_else(|| ParseError::Parse("treasure name out of bounds".into()))?;
            let name = String::from_utf8_lossy(bytes).trim_end_matches('\0').to_string();
            r.skip(length)?;
            let number = r.read_u32()?;
            r.skip(16)?;
            let kind = r.read_u32()?;
            r.skip(4)?;
            let proto_id = r.read_u32()?;
            let maps = r.read_u32()? as usize;
            r.skip(4 * maps)?;
            let resource = r.read_u32()?;
            let amount = r.read_f32()?;
            Ok((number, CatalogueEntry {
                name, proto_id,
                kind: reward_kind(kind),
                resource: resource_name(resource),
                amount: round(amount),
            }, end))
        };
        if let Ok((number, entry, end)) = read() {
            entries.insert(number, entry);
            pos = end;
        }
    }
    entries
}

fn reward_kind(id: u32) -> &'static str {
    match id {
        1 => "resource",
        2 => "spawn_unit",
        4 => "speed",
        5 => "hitpoints",
        6 => "convert_unit",
        7 => "tech",
        _ => "unknown",
    }
}

fn resource_name(id: u32) -> Option<&'static str> {
    match id {
        0 => Some("coin"),
        1 => Some("wood"),
        2 => Some("food"),
        5 => Some("xp"),
        6 => Some("shipments"),
        8 => Some("influence"),
        _ => None,
    }
}

/// `Tm`: u32 2, u32 slots, u32 count, then a `Tr` chunk per trade route.
fn parse_trade_routes(data: &[u8], start: usize) -> Result<Vec<TradeRoute>> {
    let mut from = start;
    while let Some(at) = search(data, b"Tm", from) {
        from = at + 2;
        let mut r = Reader::from_offset(data, at);
        let Ok(end) = open_chunk(&mut r, b"Tm") else { continue };
        if r.read_u32()? != 2 {
            continue;
        }
        r.skip(4)?;
        let routes: Result<Vec<_>> = (0..r.read_u32()?).map(|_| parse_trade_route(&mut r)).collect();
        if let (Ok(routes), true) = (routes, r.pos() == end) {
            return Ok(routes);
        }
    }
    Err(ParseError::Parse("no trade routes".into()))
}

/// `Tr`: six u32, the kind, u32, a `QT` chunk with the tiles it covers, then a
/// counted list of f32 x, y, z points.
fn parse_trade_route(r: &mut Reader) -> Result<TradeRoute> {
    let end = open_chunk(r, b"Tr")?;
    r.skip(24)?;
    let kind = r.read_string()?.unwrap_or_default();
    r.skip(4)?;
    let tiles_end = open_chunk(r, b"QT")?;
    r.set_pos(tiles_end);
    let mut points = Vec::new();
    for _ in 0..r.read_u32()? {
        let x = r.read_f32()?;
        r.skip(4)?;
        points.push([round(x), round(r.read_f32()?)]);
    }
    if r.pos() > end {
        return Err(ParseError::Parse("trade route runs past its chunk".into()));
    }
    r.set_pos(end);
    Ok(TradeRoute { kind, points })
}

/// Name of the random map, from the `RN` chunk (map name, then the name again
/// with the seed and player count). Single-player games have it only here.
pub fn map_name(data: &[u8]) -> Option<String> {
    let mut from = 0;
    while let Some(at) = search(data, b"RN", from) {
        from = at + 2;
        let mut r = Reader::from_offset(data, at);
        let Ok(end) = open_chunk(&mut r, b"RN") else { continue };
        if end - r.pos() > 1000 {
            continue;
        }
        if let (Ok(Some(name)), Ok(Some(full))) = (r.read_string(), r.read_string()) {
            if r.pos() <= end && full.starts_with(&format!("{name}/")) {
                return Some(name);
            }
        }
    }
    None
}

fn round(v: f32) -> f64 {
    (v as f64 * 100.0).round() / 100.0
}
