use crate::binary::{Reader, search};
use crate::error::{ParseError, Result};
use serde_json::Value;
use std::collections::HashMap;

pub fn read_format_version(data: &[u8]) -> Result<(usize, u32)> {
    let mut r = Reader::new(data);
    let version = r.read_u32()?;
    if version < 3 || version > 5 {
        return Err(ParseError::UnsupportedVersion(version));
    }
    Ok((r.pos(), version))
}

pub fn read_game_version(data: &[u8], fmt_version: u32) -> Result<(usize, String, String)> {
    let offset = if fmt_version == 3 { 0x10b } else { 0x111 };
    let mut r = Reader::from_offset(data, offset);
    let version_string = r
        .read_string()?
        .ok_or_else(|| ParseError::Parse("Could not read version string".into()))?;

    // Parse "EXE_VERSION BUILD_NUMBER" format
    let parts: Vec<&str> = version_string.splitn(3, char::is_whitespace).collect();
    if parts.len() < 2 {
        return Err(ParseError::Parse(format!(
            "Unexpected version format: {}",
            version_string
        )));
    }
    Ok((r.pos(), parts[0].to_string(), parts[1].to_string()))
}

pub fn parse_settings(data: &[u8], end_position: usize) -> HashMap<String, Value> {
    let end_pos = if end_position == 0 {
        search(data, b"\x00\x00\x00\x44\x6b", 0).unwrap_or(20000)
    } else {
        end_position
    };

    let mut fields: HashMap<String, Value> = HashMap::new();
    let mut position: usize = 0;
    let mut skip_count: usize = 0;
    let mut consecutive_empty: usize = 0;

    while position < end_pos && position + 4 < data.len() {
        if position + 2 > data.len() {
            break;
        }
        let ch = u16::from_le_bytes([data[position], data[position + 1]]);
        // 0-9, A-Z, a-z, _
        let is_ascii_alnum = matches!(ch, 0x30..=0x39 | 0x41..=0x5A | 0x61..=0x7A | 0x5F);

        if is_ascii_alnum {
            if skip_count >= 4 && position >= 4 {
                let length_offset = position - 4;
                if let Ok(str_len) = Reader::from_offset(data, length_offset).read_u32() {
                    let str_len = str_len as usize;
                    if str_len > 0 && str_len < 200 {
                        let word_end = position + str_len * 2;
                        if word_end <= data.len() {
                            if let Some(word) = decode_utf16le_slice(&data[position..word_end]) {
                                if word.len() == str_len
                                    && word
                                        .chars()
                                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                                {
                                    position = word_end;
                                    if position + 4 > data.len() {
                                        break;
                                    }
                                    let dtype = u32::from_le_bytes(
                                        data[position..position + 4].try_into().unwrap(),
                                    );
                                    position += 4;

                                    match dtype {
                                        1 => {
                                            // float
                                            if position + 4 <= data.len() {
                                                let val = f32::from_le_bytes(
                                                    data[position..position + 4].try_into().unwrap(),
                                                );
                                                position += 4;
                                                fields.insert(word, Value::from(val as f64));
                                                consecutive_empty = 0;
                                            }
                                        }
                                        2 => {
                                            // u32
                                            if position + 4 <= data.len() {
                                                let val = u32::from_le_bytes(
                                                    data[position..position + 4].try_into().unwrap(),
                                                );
                                                position += 4;
                                                fields.insert(word, Value::from(val as u64));
                                                consecutive_empty = 0;
                                            }
                                        }
                                        5 => {
                                            // bool
                                            if position < data.len() {
                                                let val = data[position] != 0;
                                                position += 1;
                                                fields.insert(word, Value::from(val));
                                                consecutive_empty = 0;
                                            }
                                        }
                                        9 => {
                                            // string
                                            if position + 4 <= data.len() {
                                                let slen = u32::from_le_bytes(
                                                    data[position..position + 4]
                                                        .try_into()
                                                        .unwrap(),
                                                ) as usize;
                                                if slen > 100 {
                                                    position -= 4; // rewind
                                                } else {
                                                    position += 4;
                                                    if position + slen * 2 <= data.len() {
                                                        if let Some(s) = decode_utf16le_slice(
                                                            &data[position..position + slen * 2],
                                                        ) {
                                                            fields.insert(word, Value::from(s));
                                                            consecutive_empty = 0;
                                                        }
                                                        position += slen * 2;
                                                    }
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                    skip_count = 0;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
            position += 2;
            skip_count = 0;
        } else {
            position += 1;
            skip_count += 1;
            consecutive_empty += 1;
            if consecutive_empty > 500 {
                break;
            }
        }
    }

    fields
}

/// A player record extracted from a "BP" (binary player) block.
///
/// Single-player recordings do not contain the UTF-16 key-value settings
/// table that multiplayer recordings have. Instead, player data lives in
/// per-player binary blocks deep in the world-state section:
///
/// ```text
/// 01 'B' 'P'
///   u32  block_size
///   u32  0xfc (unknown, observed constant 252)
///   'P1' u32 p1_len
///        u32 player_id        (0 = Mother Nature / Gaia)
///        u8  unknown
///        u32 name_len; UTF-16LE name
///        u32 0; i32 -1
///        u8  player_type      (0 = human, 1 = AI, 3 = nature)
///        i32 id_again
///        u32 unknown (15); u32 0
///   'P2' u32 p2_len
///        u32 1
///        u32 civ_id           (matches CIV_MAP ids)
///        ...
/// ```
///
/// Verified against controlled SP replays: civ_id matched the known civ in
/// hausa_age2 (40), ethiopian_age2 (39), jp_gather_food_afk (19),
/// lakota_bb (16), brit_toggle_rocket (2), china_summer_palace (20), and the
/// AI civ matched its leader name in all of them.
pub struct BpPlayer {
    pub slot_id: u32,
    pub name: String,
    pub player_type: u8,
    pub civ_id: u32,
}

pub fn parse_bp_players(data: &[u8]) -> Vec<BpPlayer> {
    let mut players: Vec<BpPlayer> = Vec::new();
    let mut position = 0usize;

    while let Some(idx) = search(data, b"\x01BP", position) {
        position = idx + 1;
        let parsed = (|| -> Option<BpPlayer> {
            let mut r = Reader::from_offset(data, idx + 3);
            let _block_size = r.read_u32().ok()?;
            let _const_fc = r.read_u32().ok()?;
            if r.pos() + 2 > data.len() || &data[r.pos()..r.pos() + 2] != b"P1" {
                return None;
            }
            r.skip(2).ok()?;
            let _p1_len = r.read_u32().ok()?;
            let slot_id = r.read_u32().ok()?;
            if slot_id > 16 {
                return None;
            }
            r.skip(1).ok()?;
            let name_len = r.read_u32().ok()? as usize;
            if name_len == 0 || name_len > 100 || r.pos() + name_len * 2 > data.len() {
                return None;
            }
            let name = decode_utf16le_slice(&data[r.pos()..r.pos() + name_len * 2])?;
            r.skip(name_len * 2).ok()?;
            r.skip(4).ok()?; // u32 0
            r.skip(4).ok()?; // i32 -1
            let player_type = r.read_byte().ok()?;
            r.skip(4).ok()?; // id_again
            r.skip(4).ok()?; // unknown (15)
            r.skip(4).ok()?; // u32 0
            if r.pos() + 2 > data.len() || &data[r.pos()..r.pos() + 2] != b"P2" {
                return None;
            }
            r.skip(2).ok()?;
            let _p2_len = r.read_u32().ok()?;
            r.skip(4).ok()?; // u32 1
            let civ_id = r.read_u32().ok()?;
            Some(BpPlayer {
                slot_id,
                name,
                player_type,
                civ_id,
            })
        })();
        if let Some(p) = parsed {
            // Keep only the first block seen per slot.
            if !players.iter().any(|e| e.slot_id == p.slot_id) {
                players.push(p);
            }
        }
    }
    players.sort_by_key(|p| p.slot_id);
    players
}

fn decode_utf16le_slice(data: &[u8]) -> Option<String> {
    let chars: Vec<u16> = data
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16(&chars).ok()
}
