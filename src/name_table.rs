use crate::binary::search;
use std::collections::HashMap;

fn parse_name_table(data: &[u8], start: usize, max_entries: usize) -> Vec<String> {
    let mut names = Vec::new();
    let mut pos = start;
    for _ in 0..max_entries {
        if pos + 4 >= data.len() {
            break;
        }
        let length = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        if length < 1 || length > 200 {
            break;
        }
        let name_end = pos + 4 + length - 1;
        if name_end > data.len() {
            break;
        }
        let name_bytes = &data[pos + 4..name_end];
        match std::str::from_utf8(name_bytes) {
            Ok(s) if s.chars().all(|c| c.is_ascii() && !c.is_ascii_control()) => {
                names.push(s.to_string());
            }
            _ => break,
        }
        pos = pos + 4 + length;
    }
    names
}

fn find_table_start(data: &[u8], known_offset: usize) -> usize {
    let mut pos = known_offset;
    while pos >= 4 {
        let prev_null = pos - 1;
        if data[prev_null] != 0 {
            break;
        }
        let name_end = prev_null;
        let mut name_start = prev_null - 1;
        while name_start > 0 && data[name_start] >= 32 && data[name_start] < 127 {
            if name_start == 0 {
                break;
            }
            name_start -= 1;
        }
        name_start += 1;
        if name_start < 4 {
            break;
        }
        let length_pos = name_start - 4;
        let length_val =
            u32::from_le_bytes(data[length_pos..length_pos + 4].try_into().unwrap()) as usize;
        let expected_name_len = name_end - name_start;
        if length_val != expected_name_len + 1 || length_val < 1 || length_val > 200 {
            break;
        }
        pos = length_pos;
    }
    pos
}

pub fn extract_name_tables(data: &[u8]) -> (HashMap<u32, String>, HashMap<u32, String>) {
    let mut proto_map: HashMap<u32, String> = HashMap::new();
    let mut tech_map: HashMap<u32, String> = HashMap::new();

    // Proto table: anchor on "Settler\0\x08\x00\x00\x00Pikeman"
    if let Some(settler_idx) = search(data, b"Settler\x00\x08\x00\x00\x00Pikeman", 0) {
        if settler_idx > 4 {
            let table_start = find_table_start(data, settler_idx - 4);
            for (i, name) in parse_name_table(data, table_start, 10000)
                .into_iter()
                .enumerate()
            {
                proto_map.insert(i as u32, name);
            }
        }
    }

    // Tech table: anchor on "HuntingDogs\0" with length == 12
    if let Some(hd_idx) = search(data, b"HuntingDogs\x00", 0) {
        if hd_idx > 4 {
            let hd_len = u32::from_le_bytes(data[hd_idx - 4..hd_idx].try_into().unwrap());
            if hd_len == 12 {
                let table_start = find_table_start(data, hd_idx - 4);
                for (i, name) in parse_name_table(data, table_start, 10000)
                    .into_iter()
                    .enumerate()
                {
                    tech_map.insert(i as u32, name);
                }
            }
        }
    }

    (proto_map, tech_map)
}

/// Units and, after them, unit types such as `AbstractCavalry`, in the order of the numbers that the game gives them.
pub fn units_and_types(data: &[u8]) -> Vec<String> {
    match search(data, b"\x10\x00\x00\x00AbstractCavalry\x00", 0) {
        Some(at) => parse_name_table(data, find_table_start(data, at), 10000),
        None => Vec::new(),
    }
}
