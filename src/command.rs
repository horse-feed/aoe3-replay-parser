use crate::binary::{search, Reader};
use crate::error::{ParseError, Result};
use crate::game_files::GameFiles;
use crate::lookup::{ai_prompt_name, command_name, proto_name, tech_name};
use crate::types::*;
use serde_json::Value;
use std::collections::HashMap;

// ── Frame flags ──────────────────────────────────────────────────────────────
// The byte after the 25 checksums says which optional parts the frame has.

const CAMERA_X: u8 = 0x02;
const CAMERA_Y: u8 = 0x04;
const CAMERA_Z: u8 = 0x08;
const CAMERA_DIRECTION: u8 = 0x10; // forward, up and right vectors
const COMMANDS: u8 = 0x20; // u8 count
const MANY_COMMANDS: u8 = 0x40; // u32 count
const SELECTION: u8 = 0x80;

// ── Payload sizes for commands with fixed-size payloads ──────────────────────

fn payload_size(cmd_id: u32) -> Option<usize> {
    match cmd_id {
        1 => Some(4),
        3 => Some(44),
        4 => Some(25),
        6 => Some(36),
        9 => Some(0),
        18 => Some(4),
        19 => Some(17),
        23 => Some(6),
        24 => Some(12),
        25 => Some(6),
        26 => Some(4),
        34 => Some(0),
        35 => Some(4),
        37 => Some(5),
        44 => Some(8),
        46 => Some(8),
        48 => Some(9),
        53 => Some(8),
        57 => Some(12),
        58 => Some(4),
        61 => Some(8),
        62 => Some(4),
        63 => Some(16),
        64 => Some(0),
        65 => Some(4),
        66 => Some(8),
        67 => Some(12),
        71 => Some(4),
        72 => Some(16),
        73 => Some(0),
        78 => Some(0),
        _ => None,
    }
}

// ── Resource names, for market_trade and tribute ────────────────────────────────────

fn resource_name(id: u32) -> &'static str {
    match id {
        0 => "coin",
        1 => "wood",
        2 => "food",
        _ => "unknown",
    }
}

/// set_stance is 12 bytes from this build at the latest, 8 up to 386756.
const FIRST_KNOWN_LONG_STANCE_BUILD: u32 = 608482;

/// Layout changes in old builds, each with the last build seen without it and the first
/// with it. All of them add bytes at the end of a payload.
const MOVE_24_TO_32: (u32, u32) = (174943, 178653);
const TRAIN_14_TO_15: (u32, u32) = (152776, 154583);
const TRAIN_15_TO_16: (u32, u32) = (201696, 205665);
const ABILITY_36_TO_37: (u32, u32) = (136097, 149565);
const GATE_5_TO_6: (u32, u32) = (151394, 155704);
const SHIPMENT_POINT_4_TO_8: (u32, u32) = (161253, 169326);
const SPAWN_12_TO_16: (u32, u32) = (151394, 154583);

/// Whether a payload has the bytes that a change added. The build decides; for one in the
/// gap, the place where the command ends does. `at` is where the short payload ends.
fn has_added(r: &Reader, build_number: u32, (last_without, first_with): (u32, u32), at: usize, added: usize) -> bool {
    if build_number <= last_without {
        return false;
    }
    build_number >= first_with || ends_at(r.data(), at + added) || !ends_at(r.data(), at)
}

/// True if a command can end at `pos`: another one starts there, or the frame ends after
/// an optional selection.
fn ends_at(data: &[u8], pos: usize) -> bool {
    let frame_ends = |at: usize| data.get(at) == Some(&0) && data.get(at + 1..).is_some_and(|d| d.starts_with(FRAME_MARKER));
    looks_like_subcommand(data, pos)
        || frame_ends(pos)
        || data.get(pos).is_some_and(|&n| frame_ends(pos + 1 + 4 * n as usize))
}

/// The flag bytes in the common prefix (one u16 or two, low bits first).
struct OrderFlags(u32);

impl OrderFlags {
    fn read(r: &mut Reader, len: usize) -> Result<Self> {
        let mut bits = 0;
        for i in 0..len {
            let byte = r.read_byte()? as u32;
            if i < 4 {
                bits |= byte << (8 * i);
            }
        }
        Ok(Self(bits))
    }

    /// Added after the unit's earlier orders (shift held).
    fn queued(&self) -> bool { self.0 & 0x2 != 0 }

    // The upper half means something different for each command.
    fn bell_on(&self) -> bool { self.0 & 0x1_0000 != 0 }
    fn patrol(&self) -> bool { self.0 & 0x1_0000 != 0 }
    fn attack_move(&self) -> bool { self.0 & 0x4_0000 != 0 }
    fn shipment_cancel(&self) -> bool { self.0 & 0x4_0000 != 0 }
}

/// What a human asks of an allied AI, cmd 41.
fn ai_request_name(id: u32) -> &'static str {
    match id {
        1 => "attack",
        3 => "tribute",
        4 => "tribute_over_time",
        5 => "cancel_all",
        7 => "train",
        8 => "strategy",
        9 => "destroy_building",
        _ => "unknown",
    }
}

// Phrases for cmd 44, from build 608630 test games.
fn cheat_name(id: u32) -> Option<&'static str> {
    Some(match id {
        0 => "medium rare please",
        1 => "<censored>",
        2 => "give me liberty or give me coin",
        3 => "trade plz",
        4 => "nova & orion",
        5 => "A recent study indicated that 100% of herdables are obese",
        6 => "x marks the spot",
        7 => "blah blah blah",
        8 => "this is too hard",
        9 => "speed always wins",
        10 => "sooo good",
        11 => "o Canada 2005",
        12 => "wee ooh wee ooh",
        13 => "tuck tuck tuck", // not typed; the only phrase left for the only id left
        14 => "where's that axe?",
        15 => "ya gotta make do with what ya got",
        16 => "we <3 fluffy!1!",
        17 => "wuv woo vol.2",
        18 => "don't kick the pitbull",
        19 => "mustard relish and burning oil",
        20 => "ding ding ding",
        21 => "a whole lot of love",
        22 => "ms screenshot toggle",
        23 => "cowhax",
        24 => "social media",
        25 => "I spit on you",
        26 => "trojan cow",
        27 => "honey badger don't give a",
        28 => "the king of all beasts",
        29 => "red pocket",
        30 => "granny nanny",
        31 => "venividivinci",
        32 => "release the hounds",
        33 => "devasd",
        34 => "mercator",
        // Only number 0 was typed; 1 to 8 fill the ids up to the next known one.
        35 => "all your base are belong to us 0",
        36 => "all your base are belong to us 1",
        37 => "all your base are belong to us 2",
        38 => "all your base are belong to us 3",
        39 => "all your base are belong to us 4",
        40 => "all your base are belong to us 5",
        41 => "all your base are belong to us 6",
        42 => "all your base are belong to us 7",
        43 => "all your base are belong to us 8",
        44 => "safari",
        45 => "feeling whelmed now?",
        46 => "flying dutchman",
        47 => "I don't exist",
        // freerefill2 to 8 were not typed; they fill the ids up to 63.
        48 => "snowproblem",
        49 => "frozenfatih",
        50 => "huehuehue",
        51 => "anyportinastorm",
        52 => "capybaranation",
        53 => "doppelgaenger",
        54 => "removethiscivfromthegame",
        55 => "freerefill1",
        56 => "freerefill2",
        57 => "freerefill3",
        58 => "freerefill4",
        59 => "freerefill5",
        60 => "freerefill6",
        61 => "freerefill7",
        62 => "freerefill8",
        63 => "powerranger",
        _ => return None,
    })
}

// ── Stance name lookup for set_stance ───────────────────────────────────────

fn stance_name(id: u32) -> &'static str {
    match id {
        0 => "Default",
        1 => "Stealth",
        2 => "Bombard",
        3 => "Limber",
        4 => "Volley",
        5 => "InfantryStagger",
        6 => "CavalryStagger",
        7 => "InfantryMelee",
        8 => "CavalryMelee",
        9 => "Trample",
        10 => "Cover",
        11 => "InfantryDefend",
        12 => "CavalryDefend",
        13 => "StandGround",
        14 => "ShipNormal",
        15 => "ShipLine",
        16 => "ShipWedge",
        17 => "ShipSquare",
        18 => "ShipCircle",
        19 => "VolleyPirate",
        20 => "CavalryMeleeLance",
        21 => "NizamDefend",
        22 => "NizamStandGround",
        23 => "ShipNoFormation",
        24 => "QuakerGunCulverin",
        25 => "QuakerGunFalconet",
        26 => "QuakerGunGatlingGun",
        27 => "QuakerGunMortar",
        28 => "QuakerGunHorseArtillery",
        29 => "QuakerGunHeavyCannon",
        30 => "SolidShot",
        31 => "ExplosiveShot",
        32 => "GriotMallets",
        33 => "GriotHands",
        34 => "GriotNoSound",
        35 => "GriotTrumpet",
        36 => "VolleyInsurgente",
        37 => "ShipStealth",
        _ => "unknown",
    }
}

// ── Subcommand header probe ──────────────────────────────────────────────────
// True if a plausible subcommand header starts at `pos`: byte 0x01, a small
// command id, then (after the 12-byte cancel prefix for cmd 14 and one more
// byte) a small player slot. Used to choose between build-dependent payload
// sizes without knowing the build boundary.

fn looks_like_subcommand(data: &[u8], pos: usize) -> bool {
    let u32_at = |p: usize| -> Option<u32> {
        data.get(p..p + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if data.get(pos) != Some(&1) {
        return false;
    }
    let cmd_id = match u32_at(pos + 1) {
        Some(v) if v <= 100 => v,
        _ => return false,
    };
    let slot_pos = pos + 5 + if cmd_id == 14 { 12 } else { 0 } + 1;
    matches!(u32_at(slot_pos), Some(slot) if slot <= 16)
}

// ── Subcommand parser ────────────────────────────────────────────────────────

fn parse_subcommand(
    r: &mut Reader,
    duration: u32,
    build_number: u32,
    files: &GameFiles,
    actions: &mut Vec<GameAction>,
) -> Result<()> {
    // 1. Skip 1 byte (unknown)
    r.skip(1)?;

    // 2. Read command_id
    let command_id = r.read_u32()?;

    // 3. Cancel prefix
    let mut cancel_a: i32 = 0;
    let mut cancel_b: i32 = 0;
    let mut cancel_c: i32 = 0;
    if command_id == 14 {
        cancel_a = r.read_i32()?;
        cancel_b = r.read_i32()?;
        cancel_c = r.read_i32()?;
    }

    // 4. Common prefix
    r.skip(1)?;
    let player_slot_id = r.read_u32()?;
    r.skip(12)?;
    let unknown0 = r.read_u32()?;
    if unknown0 == 1 {
        r.skip(4)?;
    }
    let unknown1 = r.read_u32()?;
    let selected_count = r.read_u32()?;
    if selected_count > 500 {
        return Err(ParseError::Parse(format!(
            "selected_count too large: {}",
            selected_count
        )));
    }

    // 5. Selected entities
    let mut selected_ids: Vec<u32> = Vec::with_capacity(selected_count as usize);
    for _ in 0..selected_count {
        selected_ids.push(r.read_u32()?);
    }

    // 6. Positions (f32 x, y, z each). A ground move keeps its destination here,
    //    while x/y/z in its payload are all -1.
    let position_count = r.read_u32()?;
    if position_count > 100_000 {
        return Err(ParseError::Parse(format!("position_count too large: {}", position_count)));
    }
    let mut last_position: Option<(f32, f32, f32)> = None;
    if command_id == 0 {
        for _ in 0..position_count {
            last_position = Some((r.read_f32()?, r.read_f32()?, r.read_f32()?));
        }
    } else {
        r.skip(position_count as usize * 12)?;
    }

    // 7. unk_count bytes
    let unk_count = r.read_u32()?;
    if unk_count > 500 {
        return Err(ParseError::Parse(format!(
            "unk_count too large: {}",
            unk_count
        )));
    }
    let flags = OrderFlags::read(r, unk_count as usize)?;

    // 8. Fixed trailer, ending in the AI plan that gave the order (-1 for humans)
    r.skip(1 + 16)?;
    let ai_plan_id = r.read_i32()?;

    // 9. Command-specific payload
    let mut details: HashMap<String, Value> = HashMap::new();
    let mut place = None;
    let mut height_and_facing = None;
    if flags.queued() && matches!(command_id, 0 | 3 | 12) {
        details.insert("queued".into(), Value::Bool(true));
    }
    if ai_plan_id != -1 {
        details.insert("ai_plan_id".into(), Value::from(ai_plan_id));
    }

    match command_id {
        0 => {
            // move - 32 bytes:
            //   u32 target_entity_id (0xFFFFFFFF = ground move)
            //   u32 unknown (observed 0)
            //   f32 x, f32 y, f32 z   (all -1.0 for a ground move, whose
            //                          destination is in the common prefix)
            //   f32 unknown (observed 1.0)
            //   i32 -1, i32 -1
            // Earlier decode read x/y/z at offset 0 and treated the always-0xFF
            // byte at offset 24 as an "attack move" flag; both were wrong.
            let payload_start = r.pos();
            let target_entity = r.read_u32()?;
            r.skip(4)?; // unknown, observed 0
            let mut x = r.read_f32()?;
            let mut y = r.read_f32()?;
            let mut z = r.read_f32()?;
            if target_entity == 0xFFFFFFFF {
                if let Some(p) = last_position {
                    (x, y, z) = p;
                }
            } else {
                details.insert("target_entity_id".into(), Value::from(target_entity));
            }
            details.insert("x".into(), Value::from(round2(x)));
            details.insert("y".into(), Value::from(round2(y)));
            details.insert("z".into(), Value::from(round2(z)));
            details.insert("selected_count".into(), Value::from(selected_count));
            if flags.attack_move() {
                details.insert("attack_move".into(), Value::Bool(true));
            }
            if flags.patrol() {
                details.insert("patrol".into(), Value::Bool(true));
            }
            // Two i32, always -1, that old builds do not have.
            r.set_pos(payload_start + 24);
            if has_added(r, build_number, MOVE_24_TO_32, payload_start + 24, 8) {
                r.skip(8)?;
            }
        }
        1 => {
            // research - total payload: 4 bytes
            let tech_id = r.read_u32()?;
            details.insert("tech_id".into(), Value::from(tech_id));
            details.insert("tech_name".into(), Value::from(tech_name(tech_id)));
        }
        2 => {
            // train - total payload: 14 bytes, and if unknown1 in {0,2} one or two
            // more, which came with builds 154583 and 205665
            let payload_start = r.pos();
            let mut size = 14;
            if unknown1 == 0 || unknown1 == 2 {
                for change in [TRAIN_14_TO_15, TRAIN_15_TO_16] {
                    size += has_added(r, build_number, change, payload_start + size, 1) as usize;
                }
            }
            let proto_id = r.read_u32()?;
            if proto_id == 0xFFFFFFFF {
                // Shipment: the next u32 is the card's position in the player's
                // sorted deck (see shipment::resolve_shipment_cards).
                let card_index = r.read_u32()?;
                details.insert("card_index".into(), Value::from(card_index));
                // 1 = the extra cards the United States and Mexico get from
                // federal states; card_index then counts within those.
                if size > 14 {
                    r.set_pos(payload_start + 14);
                    if r.read_byte()? == 1 {
                        details.insert("federal_card".into(), Value::Bool(true));
                    }
                }
                details.insert("is_spawn".into(), Value::Bool(true));
                details.insert("proto_name".into(), Value::from("spawn_queue"));
            } else {
                details.insert("is_spawn".into(), Value::Bool(false));
                details.insert("proto_id".into(), Value::from(proto_id));
                details.insert("proto_name".into(), Value::from(proto_name(proto_id)));
                // Units ordered by this one click: 1, or 5 with shift held.
                r.set_pos(payload_start + 9);
                details.insert("count".into(), Value::from(r.read_byte()?));
            }
            // Reset to start and skip the correct total
            r.set_pos(payload_start);
            r.skip(size)?;
            // Newer builds append a trailing u32 0xFFFFFFFF to the train
            // payload (334/334 trains in build 608482; 0 of ~7300 sampled in
            // builds <= 386756). The first build that has it is unknown, so
            // detect it structurally instead of by build number: a following
            // subcommand always starts with byte 0x01 and a small command id,
            // never 0xFF. Not consuming it desynced every frame where a train
            // was followed by another subcommand.
            let p = r.pos();
            if p + 4 <= r.len() && r.data()[p..p + 4] == [0xFF, 0xFF, 0xFF, 0xFF] {
                r.skip(4)?;
            }
        }
        3 => {
            // build (train_build) - total payload: 44 bytes
            let proto_id = r.read_u32()?;
            details.insert("proto_id".into(), Value::from(proto_id));
            details.insert("proto_name".into(), Value::from(proto_name(proto_id)));
            // Position, then a unit vector giving the facing (0, 0, -1 by default).
            let mut values = [0.0; 6];
            for (key, value) in ["x", "y", "z", "facing_x", "facing_y", "facing_z"].iter().zip(&mut values) {
                *value = r.read_f32()?;
                details.insert((*key).into(), Value::from(round2(*value)));
            }
            place = Some([values[0], values[2]]);
            height_and_facing = Some([values[1], values[3], values[4], values[5]]);
            r.skip(8)?; // always FF
            // Set only for Trading Posts: which kind of socket, then the trade
            // route's number or the native civ's id.
            let (socket, id) = (r.read_u32()?, r.read_u32()?);
            match socket {
                0xFFFFFFFF => {}
                17 => {
                    details.insert("socket".into(), Value::from("trade_route"));
                    details.insert("trade_route".into(), Value::from(id));
                }
                18 => {
                    details.insert("socket".into(), Value::from("native"));
                    details.insert("native_civ_id".into(), Value::from(id));
                    if let Some(name) = files.civ(id) {
                        details.insert("native_civ".into(), Value::from(name));
                    }
                }
                other => {
                    details.insert("socket".into(), Value::from(other));
                }
            }
        }
        7 => {
            // delete - total payload: 1 byte
            let flag = r.read_byte()?;
            details.insert("flag".into(), Value::from(flag));
        }
        18 => {
            // garrison - 4 bytes: u32 target entity id (e.g. the Town Center)
            // Verified vs explorer_garrison_on_tc / vil_garrison_on_tc (0x147).
            let start = r.pos();
            let target_entity = r.read_u32()?;
            details.insert("target_entity_id".into(), Value::from(target_entity));
            details.insert(
                "raw_payload_hex".into(),
                Value::from(hex_encode(&r.data()[start..start + 4])),
            );
        }
        4 => {
            // set_gather_point: where a building sends what it makes
            // 25 bytes: f32(x) + f32(y) + f32(z) + u32(interact_subtype) + i32(target_flag) + u32(target_entity) + u8(interact_mode)
            let x = r.read_f32()?;
            let y = r.read_f32()?;
            let z = r.read_f32()?;
            let interact_subtype = r.read_u32()?;
            let target_flag = r.read_i32()?;
            let target_entity = r.read_u32()?;
            let interact_mode = r.read_byte()?;
            details.insert("x".into(), Value::from(round2(x)));
            details.insert("y".into(), Value::from(round2(y)));
            details.insert("z".into(), Value::from(round2(z)));
            details.insert("interact_subtype".into(), Value::from(interact_subtype));
            if target_flag == -1 {
                // Sent once per human at the start: the "Economy Gather Point" game option
                details.insert("economy_gather_point_option".into(), Value::from(match interact_mode {
                    0 => "off",
                    1 => "all_buildings",
                    2 => "only_town_centers",
                    _ => "unknown",
                }));
            } else {
                details.insert("gather_point".into(), Value::from(match interact_subtype {
                    0 => "all",
                    1 => "economic",
                    2 => "military",
                    3 => "shipment",
                    _ => "unknown",
                }));
            }
            details.insert("target_flag".into(), Value::from(target_flag));
            if target_entity != 0xFFFFFFFF {
                details.insert("target_entity".into(), Value::from(target_entity));
            }
            details.insert("interact_mode".into(), Value::from(interact_mode));
        }
        12 => {
            // ability: 36 bytes + conditional 1, which came with build 149565 at the latest
            // u32(command_index) + f32(x) + f32(y) + f32(z) + f32(x_dup) + f32(y_dup) + f32(z_dup) + u32(target_entity_id) + u32(power_id)
            // power_id: powers.xml 0-based index, set only by AI players (else 0xFFFFFFFF)
            let command_index = r.read_u32()?;
            let x = r.read_f32()?;
            let y = r.read_f32()?;
            let z = r.read_f32()?;
            r.skip(12)?; // skip duplicate xyz
            let target_entity_id = r.read_u32()?;
            let power_id = r.read_u32()?;
            if unknown1 == 0 && has_added(r, build_number, ABILITY_36_TO_37, r.pos(), 1) {
                r.skip(1)?;
            }
            details.insert("command_index".into(), Value::from(command_index));
            let (name, unit) = match files.abilities.get(command_index as usize) {
                Some((name, unit)) => (name.clone(), Some(unit.as_str())),
                None => (format!("ability_{}", command_index), None),
            };
            details.insert("command_name".into(), Value::from(name));
            if let Some(unit) = unit {
                details.insert("ability_unit".into(), Value::from(unit));
            }
            details.insert("x".into(), Value::from(round2(x)));
            details.insert("y".into(), Value::from(round2(y)));
            details.insert("z".into(), Value::from(round2(z)));
            if target_entity_id != 0xFFFFFFFF {
                details.insert("target_entity_id".into(), Value::from(target_entity_id));
            }
            if power_id != 0xFFFFFFFF {
                details.insert("power_id".into(), Value::from(power_id));
                if let Some(name) = files.powers.get(power_id as usize) {
                    details.insert("power_name".into(), Value::from(name.as_str()));
                }
            }
        }
        13 => {
            // market_trade
            let resource_type = r.read_u32()?;
            r.skip(4)?;
            let amount = r.read_f32()?;
            details.insert("resource_type".into(), Value::from(resource_type));
            details.insert("resource_name".into(), Value::from(resource_name(resource_type)));
            let action = if amount > 0.0 { "buy" } else { "sell" };
            details.insert("action".into(), Value::from(action));
            details.insert("amount".into(), Value::from(amount.abs().round() as i64));
            // total payload is 12, we read 4+4+4=12, done
        }
        71 => {
            // sell_livestock: the selected animal
            let resource_type = r.read_u32()?;
            details.insert("resource_type".into(), Value::from(resource_type));
            details.insert("resource_name".into(), Value::from(resource_name(resource_type)));
        }
        14 => {
            // cancel - no payload; the three words before the common prefix say what
            if flags.shipment_cancel() {
                details.insert("cancel_type".into(), Value::from("shipment"));
                details.insert("queue_id".into(), Value::from(cancel_a));
                details.insert("card_index".into(), Value::from(cancel_b));
                details.insert("cancel_c".into(), Value::from(cancel_c));
            } else if cancel_a != -1 {
                details.insert("cancel_type".into(), Value::from("eject_from"));
                details.insert("entity_id".into(), Value::from(cancel_a));
            } else {
                details.insert("cancel_type".into(), Value::from("eject_all"));
            }
        }
        34 => {
            // town_bell - no payload; the flags say which way it was rung
            details.insert("bell".into(), Value::from(if flags.bell_on() { "on" } else { "off" }));
        }
        16 => {
            // resign: u32(player who is out) + u32(sender) + u32(count) + u8(1 if that player dropped out).
            // When a player drops out, everyone still there sends one about that player.
            details.insert("out_slot_id".into(), Value::from(r.read_u32()?));
            details.insert("resign_slot_id".into(), Value::from(r.read_u32()?));
            details.insert("count".into(), Value::from(r.read_u32()?));
            details.insert("dropped_out".into(), Value::from(r.read_byte()? == 1));
        }
        19 => {
            // tribute: 17 bytes = u32(resource_type) + u32(recipient_slot) + f32(amount) + f32(tax_amount) + u8(1 on the first resource of one send, 0 on the others)
            let resource_type = r.read_u32()?;
            let recipient_slot = r.read_u32()?;
            let amount = r.read_f32()?;
            let tax_amount = r.read_f32()?;
            let flag = r.read_byte()?;
            details.insert("resource_type".into(), Value::from(resource_type));
            details.insert("resource_name".into(), Value::from(resource_name(resource_type)));
            details.insert("recipient_slot".into(), Value::from(recipient_slot));
            details.insert("amount".into(), Value::from(round2(amount)));
            details.insert("tax_amount".into(), Value::from(round2(tax_amount)));
            details.insert("flag".into(), Value::from(flag));
        }
        25 => {
            // change_mode: ceremony, shrine resource, export rate, etc.
            // 6 bytes: u16 prefix + i32 mode_id
            let prefix = r.read_byte()? as u32 | ((r.read_byte()? as u32) << 8);
            let mode_id = r.read_i32()?;
            if prefix == 0xFFFF {
                details.insert("mode_id".into(), Value::from(mode_id));
                if mode_id >= 0 {
                    details.insert("mode_name".into(), Value::from(files.unit_commands.get(mode_id as usize).cloned().unwrap_or_else(|| format!("command_{mode_id}"))));
                }
            } else {
                details.insert("mode_id".into(), Value::from(-1));
                details.insert("is_ai".into(), Value::Bool(true));
            }
        }
        37 => {
            // control_group: one command per unit added, or for the units taken out. The game
            // also takes out a unit that dies. Recalling a group sends nothing.
            let action_byte = r.read_byte()?;
            let group = r.read_u32()?;
            let action = if action_byte == 1 { "add" } else { "remove" };
            details.insert("action_type".into(), Value::from(action_byte));
            details.insert("action".into(), Value::from(action));
            details.insert("group".into(), Value::from(group));
        }
        41 => {
            // ai_chat - a line from an AI player (kind 3), or a request to an
            // allied AI made in the diplomacy panel (kind 1). selected_ids holds
            // player slots here.
            // 45 bytes + 4 per value: u32 kind, u32 request, u32 argument type,
            // i32 -1, u32 0, u32 prompt_id (-1 in a request), u32 0, u32 count,
            // count x u32, u8 has_position, 3 x f32 (uninitialized without one).
            // prompt_id indexes the chatsets.xml prompt table (see
            // lookup::ai_prompt_name): 113 = ToAllyThanksForWood comes 17 ms
            // after a 100-wood tribute to that AI.
            // Arguments the request does not use keep the value of an earlier one.
            let kind = r.read_u32()?;
            let request = r.read_u32()?;
            let argument = r.read_u32()?;
            r.skip(4 + 4)?;
            let prompt_id = r.read_u32()?;
            r.skip(4)?;
            let count = r.read_u32()?;
            if count > 500 {
                return Err(ParseError::Parse(format!("ai_chat value count too large: {}", count)));
            }
            let mut values = Vec::with_capacity(count as usize);
            for _ in 0..count {
                values.push(r.read_u32()?);
            }
            let has_position = r.read_byte()? == 1;
            let position = (r.read_f32()?, r.read_f32()?, r.read_f32()?);
            let is_request = kind == 1;
            if is_request {
                details.insert("request".into(), Value::from(ai_request_name(request)));
                details.insert("request_id".into(), Value::from(request));
                match (argument, values.first()) {
                    (0, Some(&v)) => { details.insert("resource_name".into(), Value::from(resource_name(v))); }
                    (1, Some(&v)) => { details.insert("strategy_id".into(), Value::from(v)); }
                    (3, Some(&v)) => { details.insert("unit_type_id".into(), Value::from(v)); }
                    _ => {}
                }
            } else {
                details.insert("prompt_id".into(), Value::from(prompt_id));
                details.insert("prompt_name".into(), Value::from(ai_prompt_name(prompt_id)));
            }
            if !is_request {
                details.insert("has_position".into(), Value::from(has_position));
            }
            if has_position && (!is_request || matches!(request, 1 | 9)) {
                details.insert("x".into(), Value::from(round2(position.0)));
                details.insert("y".into(), Value::from(round2(position.1)));
                details.insert("z".into(), Value::from(round2(position.2)));
            }
        }
        46 => {
            // production queue change - 8 bytes: u32 + u32.
            // Second u32 0xFFFFFFFF = queued item cancelled (left-click on its
            // icon); equal to the first = autoqueue toggled.
            // The payload is NOT the building entity id (earlier decode was
            // wrong): the first u32 is a per-game incrementing counter and the
            // second is either the same value or 0xFFFFFFFF. The toggled
            // building is the selected entity in the common prefix
            // (seen in a test game).
            let payload_a = r.read_u32()?;
            let payload_b = r.read_u32()?;
            details.insert("payload_a".into(), Value::from(payload_a));
            details.insert("payload_b".into(), Value::from(payload_b));
            if payload_b == 0xFFFFFFFF {
                details.insert("queue_action".into(), Value::from("cancel"));
            } else if payload_b == payload_a {
                details.insert("queue_action".into(), Value::from("autoqueue"));
            }
            if selected_ids.len() == 1 {
                details.insert("building_id".into(), Value::from(selected_ids[0]));
            } else if !selected_ids.is_empty() {
                details.insert(
                    "building_ids".into(),
                    Value::from(selected_ids.clone()),
                );
            }
        }
        48 => {
            // ransom_confirm - follows cmd 62, 9 bytes: u32 + u32 + u8
            let tc_entity_id = r.read_u32()?;
            let killer_entity_id = r.read_u32()?;
            let killer_slot = r.read_byte()?;
            details.insert("tc_entity_id".into(), Value::from(tc_entity_id));
            details.insert("killer_entity_id".into(), Value::from(killer_entity_id));
            details.insert("killer_slot".into(), Value::from(killer_slot));
        }
        53 => {
            // set_stance - 8 bytes in builds <= 386756: u32 stance_id + u32
            // (uninitialized). 12 bytes in build 608482: u32 stance_id +
            // u32 (proto id of the selected unit type) + u32 (uninitialized).
            // The first build with the 12-byte form is unknown, so between the
            // known builds pick the size structurally: take 12 only when a
            // subcommand header starts at +12 and not at +8.
            let start = r.pos();
            let stance_id = r.read_u32()?;
            details.insert("stance_id".into(), Value::from(stance_id));
            details.insert("stance_name".into(), Value::from(stance_name(stance_id)));
            let second = r.read_u32()?;
            if build_number >= FIRST_KNOWN_LONG_STANCE_BUILD
                || (!looks_like_subcommand(r.data(), start + 8)
                    && looks_like_subcommand(r.data(), start + 12))
            {
                details.insert("unit_proto_id".into(), Value::from(second));
                details.insert("unit_proto_name".into(), Value::from(proto_name(second)));
                r.skip(4)?;
            }
        }
        63 => {
            // triggered_spawn - Levy/Conscription, Community Plaza, Federal State spawns
            let proto_id = r.read_u32()?;
            let entity_id = r.read_u32()?;
            let civ_group = r.read_u32()?;
            details.insert("proto_id".into(), Value::from(proto_id));
            details.insert("entity_id".into(), Value::from(entity_id));
            details.insert("civ_group".into(), Value::from(civ_group));
            // Missing in old builds.
            if has_added(r, build_number, SPAWN_12_TO_16, r.pos(), 4) {
                details.insert("modifier_id".into(), Value::from(r.read_u32()?));
            }
            details.insert("proto_name".into(), Value::from(proto_name(proto_id)));
        }
        62 => {
            // trigger_ability: ransom, levy, town defense, etc.
            let ability_id = r.read_u32()?;
            details.insert("ability_id".into(), Value::from(ability_id));
        }
        61 => {
            // set_shipment_point: target building + shipment type
            details.insert("entity_id".into(), Value::from(r.read_u32()?));
            // Old builds have one point for all shipments and no type.
            if has_added(r, build_number, SHIPMENT_POINT_4_TO_8, r.pos(), 4) {
                let shipment_type = r.read_u32()?;
                let type_name = match shipment_type {
                    0 => "economic",
                    1 => "military",
                    2 => "both",
                    _ => "unknown",
                };
                details.insert("shipment_type".into(), Value::from(shipment_type));
                details.insert("shipment_type_name".into(), Value::from(type_name));
            }
        }
        66 => {
            // deck_select
            let deck_id = r.read_u32()?;
            let card_id = r.read_u32()?;
            details.insert("deck_id".into(), Value::from(deck_id));
            details.insert("card_id".into(), Value::from(card_id));
            if card_id != 0xFFFFFFFF {
                details.insert("card_name".into(), Value::from(tech_name(card_id)));
            }
        }
        44 => {
            // cheat - a cheat code was entered (SP only, human slot).
            // 8 bytes: u32 cheat_id + u32 unknown (always 2).
            // cheat_id indexes the exe's hard-coded cheat table
            // (BCheatSystem::handleCheat, mCheats[index]); cheat_name()
            // holds the ids identified by typing the phrases in a test game.
            // Same command id as "cheat" in the AoM branch of the engine.
            let start = r.pos();
            let val_a = r.read_u32()?;
            let val_b = r.read_u32()?;
            details.insert("cheat_id".into(), Value::from(val_a));
            if let Some(name) = cheat_name(val_a) {
                details.insert("cheat_name".into(), Value::from(name));
            }
            details.insert("unknown_b".into(), Value::from(val_b));
            details.insert(
                "raw_payload_hex".into(),
                Value::from(hex_encode(&r.data()[start..start + 8])),
            );
        }
        23 => {
            // wall_to_gate_transform - 6 bytes: u32 target proto (always
            // CWallGate) + u8 (1) + u8 (1). Old builds have only one u8.
            let proto_id = r.read_u32()?;
            details.insert("target_proto_id".into(), Value::from(proto_id));
            details.insert("target_proto_name".into(), Value::from(proto_name(proto_id)));
            details.insert("transform_flag".into(), Value::from(r.read_byte()?));
            if has_added(r, build_number, GATE_5_TO_6, r.pos(), 1) {
                details.insert("extra_flag".into(), Value::from(r.read_byte()?));
            }
        }
        57 => {
            // set_trade_route_resource - 12 bytes: u16 trading post entity,
            // u16 4 x building slot, u32 0, u16 crate proto id, u16 0
            let start = r.pos();
            let a = r.read_u32()?;
            r.skip(4)?;
            let crate_proto_id = r.read_u32()? & 0xFFFF;
            details.insert("tp_entity_id".into(), Value::from(a & 0xFFFF));
            details.insert("tp_slot_offset".into(), Value::from(a >> 16));
            details.insert("crate_proto_id".into(), Value::from(crate_proto_id));
            insert_raw(&mut details, r, start);
        }
        58 => {
            // auto_repair - u32 id of the building to repair. Nothing is recorded
            // when repair stops; only the "Auto-Repair Disabled." message shows it.
            let start = r.pos();
            details.insert("entity_id".into(), Value::from(r.read_u32()?));
            insert_raw(&mut details, r, start);
        }
        67 => {
            // move_all_military - 3 x f32: a point on the ground
            let start = r.pos();
            for key in ["x", "y", "z"] {
                let v = r.read_f32()?;
                details.insert(key.into(), Value::from(round2(v)));
            }
            insert_raw(&mut details, r, start);
        }
        72 => {
            // chaos_ability_tokens - 16 bytes: u32 effect code (44), u32 spawned
            // token entity, u32 constant per player and game, f32 -1.0
            let start = r.pos();
            details.insert("effect_code".into(), Value::from(r.read_u32()?));
            details.insert("entity_id".into(), Value::from(r.read_u32()?));
            details.insert("unknown_id".into(), Value::from(r.read_u32()?));
            r.skip(4)?;
            insert_raw(&mut details, r, start);
        }
        80 => {
            // lombard_deposit - u32 resource, f32 amount (250 per click, 300 in 2022)
            let start = r.pos();
            let resource_type = r.read_u32()?;
            details.insert("resource_type".into(), Value::from(resource_type));
            details.insert("resource_name".into(), Value::from(resource_name(resource_type)));
            details.insert("amount".into(), Value::from(round2(r.read_f32()?)));
            insert_raw(&mut details, r, start);
        }
        _ => {
            // Default: emit raw payload hex for unknown commands, then skip
            if let Some(size) = payload_size(command_id) {
                if size > 0 && r.pos() + size <= r.len() {
                    let start = r.pos();
                    details.insert(
                        "raw_payload_hex".into(),
                        Value::from(hex_encode(&r.data()[start..start + size])),
                    );
                }
                r.skip(size)?;
            }
        }
    }

    // Setting a gather point sends cmd 4 and then a cmd 0 "move" of the building.
    if command_id == 0 {
        if let Some(last) = actions.iter().rev().find(|a| a.player_slot_id == player_slot_id) {
            if last.command_id == 4 && last.time == duration && last.selected_ids == selected_ids {
                details.insert("sets_gather_point".into(), Value::Bool(true));
            }
        }
    }

    let cmd_name = command_name(command_id);

    // Collect resign info from details if resign command
    actions.push(GameAction {
        time: duration,
        player_slot_id,
        command_id,
        command_name: cmd_name.to_string(),
        selected_ids,
        details,
        place,
        height_and_facing,
    });

    Ok(())
}

/// Decode one command that starts at the beginning of `data`. Returns it with the
/// number of bytes it takes up.
pub fn parse_command(data: &[u8], build_number: u32) -> Result<(GameAction, usize)> {
    let mut r = Reader::from_offset(data, 0);
    let mut actions = Vec::new();
    parse_subcommand(&mut r, 0, build_number, &GameFiles::default(), &mut actions)?;
    let action = actions.pop().ok_or_else(|| ParseError::Parse("no command".into()))?;
    Ok((action, r.pos()))
}

// ── Main command stream parser ───────────────────────────────────────────────

const FRAME_MARKER: &[u8] = &[0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x19];
const INITIAL_MARKER: &[u8] = &[0x9a, 0x99, 0x99, 0x3d];
/// Start of the block before the command stream. The same four bytes can turn up
/// in the map data, so the opening camera behind it has to be a real one.
pub fn find_stream_start(data: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(at) = search(data, INITIAL_MARKER, from) {
        from = at + 1;
        let flags = at + FIRST_FRAME_FLAGS;
        if data.get(flags).map_or(true, |f| f & ALL_CAMERA != ALL_CAMERA) {
            continue;
        }
        let mut r = Reader::from_offset(data, flags + 13);
        let length: f32 = (0..3).filter_map(|_| r.read_f32().ok()).map(|v| v * v).sum();
        if (length - 1.0).abs() < 0.01 {
            return Some(at);
        }
    }
    search(data, INITIAL_MARKER, 0)
}

/// Whether chat messages end with a u8 of unknown meaning: only from
/// rec_format_version 5 on, which came with a build after 207050, 208935 at the latest.
pub fn has_message_end(data: &[u8]) -> bool {
    data.first().map_or(true, |&version| version >= 5)
}

const ALL_CAMERA: u8 = CAMERA_X | CAMERA_Y | CAMERA_Z | CAMERA_DIRECTION;
/// Flags of the first frame, counted from the initial marker.
const FIRST_FRAME_FLAGS: usize = 93;

pub fn parse_commands(data: &[u8], build_number: u32, files: &GameFiles) -> Result<(u32, Vec<ChatMessage>, Vec<Resign>, Vec<GameAction>, RecorderView, Vec<(u32, u32)>, Vec<(u32, u32)>, Vec<(u32, u32, u32)>, Vec<bool>, usize)> {
    let mut object_checksums = Vec::new();
    let mut tech_checksums = Vec::new();
    let mut world_checksums = Vec::new();
    let mut shots = Vec::new();
    let mut placing: Vec<usize> = Vec::new();
    let mut chat: Vec<ChatMessage> = Vec::new();
    let mut resigns: Vec<Resign> = Vec::new();
    let mut actions: Vec<GameAction> = Vec::new();
    let mut duration: u32 = 0;
    let mut dropped_frames = 0;
    let mut misaligned_frames = 0;
    let mut view = RecorderView::default();
    let mut eye: [Option<f32>; 3] = [None; 3];
    let mut forward = [0.0f32; 3];

    let message_end = has_message_end(data);

    // 1. Find initial marker
    let start = match find_stream_start(data) {
        Some(pos) => pos,
        None => {
            return Err(ParseError::Parse(
                "Could not find initial marker 9a99993d".into(),
            ))
        }
    };

    let mut pos = start;

    // The first frame has no marker. It holds the opening camera.
    let first_flags = start + FIRST_FRAME_FLAGS;
    if data.get(first_flags).map_or(false, |f| f & ALL_CAMERA == ALL_CAMERA) {
        let mut r = Reader::from_offset(data, first_flags + 1);
        for axis in eye.iter_mut() {
            *axis = Some(r.read_f32()?);
        }
        for v in forward.iter_mut() {
            *v = r.read_f32()?;
        }
        view.camera.extend(camera_move(0, eye, forward));
    }

    // 2. Main loop: search for frame markers
    loop {
        let marker_pos = match search(data, FRAME_MARKER, pos) {
            Some(p) => p,
            None => break,
        };

        // Command byte is at marker + 113
        let cmd_offset = marker_pos + 113;
        if cmd_offset >= data.len() {
            break;
        }
        let cmd_byte = data[cmd_offset];

        let mut r = Reader::from_offset(data, cmd_offset + 1);

        // 3. Camera of the recording player: only what changed since the last frame
        let camera_bytes = 4 * (cmd_byte & (CAMERA_X | CAMERA_Y | CAMERA_Z)).count_ones() as usize
            + if cmd_byte & CAMERA_DIRECTION != 0 { 36 } else { 0 };
        if r.pos() + camera_bytes > data.len() {
            break;
        }
        for (axis, flag) in [CAMERA_X, CAMERA_Y, CAMERA_Z].into_iter().enumerate() {
            if cmd_byte & flag != 0 {
                eye[axis] = Some(r.read_f32()?);
            }
        }
        if cmd_byte & CAMERA_DIRECTION != 0 {
            for v in forward.iter_mut() {
                *v = r.read_f32()?;
            }
            r.skip(24)?;
        }

        // 4. Read messages
        let msg_count = match r.read_u32() {
            Ok(v) => v,
            Err(_) => break,
        };

        for _ in 0..msg_count {
            let from_id = match r.read_u32() {
                Ok(v) => v,
                Err(_) => break,
            };
            let to_id = match r.read_u32() {
                Ok(v) => v,
                Err(_) => break,
            };
            let buf_len = match r.read_u32() {
                Ok(v) => v,
                Err(_) => break,
            };
            let byte_len = (buf_len as usize).saturating_mul(2);
            if byte_len > r.remaining() {
                break;
            }
            let msg_bytes = &data[r.pos()..r.pos() + byte_len];
            let message = decode_utf16le(msg_bytes);
            r.skip(byte_len).ok();
            if message_end {
                r.skip(1).ok(); // unknown
            }

            chat.push(ChatMessage {
                from_id,
                to_id,
                message,
                time: duration,
            });
        }

        // 5. Read time_inc
        let time_inc = match r.read_byte() {
            Ok(v) => v,
            Err(_) => break,
        };
        duration += time_inc as u32;
        let sum = Reader::from_offset(data, marker_pos + 13 + 16 * 4).read_u32()?;
        if sum != 0 {
            object_checksums.push((duration, sum));
        }
        tech_checksums.push((duration, Reader::from_offset(data, marker_pos + 13 + 7 * 4).read_u32()?));
        shots.push(Reader::from_offset(data, marker_pos + 13 + 17 * 4).read_u32()? != 0);
        world_checksums.push((duration, Reader::from_offset(data, marker_pos + 13 + 6 * 4).read_u32()?, sum));
        // An order takes effect in the next frame. A new building is an object event there;
        // of several buildings ordered in one frame it is not known which ones it means.
        let several = placing.len() > 1;
        for i in placing.drain(..) {
            if sum == 0 || !several {
                actions[i].details.insert("placed".into(), Value::Bool(sum != 0));
            }
        }
        let ordered = actions.len();

        if let Some(now) = camera_move(duration, eye, forward) {
            if view.camera.last().map_or(true, |c| (c.x, c.z, c.height) != (now.x, now.z, now.height)) {
                view.camera.push(now);
            }
        }

        // 6. Subcommands
        let mut complete = true;
        if cmd_byte & (COMMANDS | MANY_COMMANDS) != 0 {
            let count = if cmd_byte & MANY_COMMANDS != 0 {
                match r.read_u32() {
                    Ok(v) => v,
                    Err(_) => {
                        pos = marker_pos + FRAME_MARKER.len();
                        continue;
                    }
                }
            } else {
                match r.read_byte() {
                    Ok(v) => v as u32,
                    Err(_) => {
                        pos = marker_pos + FRAME_MARKER.len();
                        continue;
                    }
                }
            };

            for _ in 0..count {
                let pre_pos = r.pos();
                match parse_subcommand(&mut r, duration, build_number, files, &mut actions) {
                    Ok(()) => {
                        // Check if the last action was a resign
                        if let Some(last) = actions.last() {
                            if last.command_id == 16 {
                                // The sender is the player resigning, unless it reports that another dropped out.
                                let dropped_out = last.details["dropped_out"] == Value::from(true);
                                let out = last.details["out_slot_id"].as_u64().map_or(0, |s| s as u32);
                                let slot_id = if dropped_out { out } else { last.player_slot_id };
                                if !resigns.iter().any(|r| r.slot_id == slot_id) {
                                    resigns.push(Resign { slot_id, time: duration, dropped_out });
                                }
                            }
                        }
                    }
                    Err(e) => {
                        dropped_frames += 1;
                        complete = false;
                        log::debug!(
                            "subcommand parse error at offset {} (t={} ms): {} - resyncing on next frame marker",
                            pre_pos, duration, e
                        );
                        // Error recovery: search for next frame marker
                        match search(data, FRAME_MARKER, pre_pos) {
                            Some(next) => {
                                r.set_pos(next);
                            }
                            None => {
                                r.set_pos(data.len());
                            }
                        }
                        break;
                    }
                }
            }
        }

        placing.extend((ordered..actions.len()).filter(|&i| actions[i].command_id == 3));

        // 7. Recording player's selection: u8 count, then entity ids
        if complete && cmd_byte & SELECTION != 0 {
            let count = r.read_byte()?;
            let ids: Vec<u32> = (0..count).map(|_| r.read_u32()).collect::<Result<_>>()?;
            if view.selections.last().map_or(true, |s| s.ids != ids) {
                view.selections.push(Selection { time: duration, ids });
            }
        }

        pos = r.pos();
        // The frame ends with a u8 count of players leaving the game (nearly always
        // 0) and a u8 slot for each. The next marker must follow.
        let end = pos + 1 + data.get(pos).map_or(0, |&n| n as usize);
        if complete && end + FRAME_MARKER.len() < data.len() && !data[end..].starts_with(FRAME_MARKER) {
            misaligned_frames += 1;
            log::debug!("frame at {} (flags {:#04x}, t={} ms) does not end at the next marker", marker_pos, cmd_byte, duration);
        }
    }

    Ok((duration, chat, resigns, actions, view, object_checksums, tech_checksums, world_checksums, shots, dropped_frames + misaligned_frames))
}

/// Where the recording player's line of sight meets height 0.
fn camera_move(time: u32, eye: [Option<f32>; 3], forward: [f32; 3]) -> Option<CameraMove> {
    let [Some(x), Some(y), Some(z)] = eye else { return None };
    let reach = if forward[1] < 0.0 { -y / forward[1] } else { 0.0 };
    Some(CameraMove {
        time,
        x: round2(x + reach * forward[0]),
        z: round2(z + reach * forward[2]),
        height: round2(y),
    })
}

// ── Helpers ──────────────────────────────────────────────────────────────────

/// Keep the undecoded bytes from `start` to the reader position alongside the fields.
fn insert_raw(details: &mut HashMap<String, Value>, r: &Reader, start: usize) {
    details.insert(
        "raw_payload_hex".into(),
        Value::from(hex_encode(&r.data()[start..r.pos()])),
    );
}

fn round2(v: f32) -> f64 {
    (v as f64 * 100.0).round() / 100.0
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn decode_utf16le(data: &[u8]) -> String {
    let chars: Vec<u16> = data
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&chars)
}
