use crate::binary::{search, Reader};
use crate::types::{Deck, Player};

fn find_deck(data: &[u8], start: usize, version: u32) -> Option<usize> {
    let pattern = b"\x00\x00\x00\x44\x6b";
    let mut pos = start;
    while pos < data.len() {
        match search(data, pattern, pos) {
            None => return None,
            Some(idx) => {
                let check_offset = idx + 5 + 4;
                if check_offset + 4 <= data.len() {
                    let check =
                        u32::from_le_bytes(data[check_offset..check_offset + 4].try_into().unwrap());
                    if check == version {
                        return Some(check_offset - 4);
                    }
                }
                pos = idx + 1;
            }
        }
    }
    None
}

/// Decks are version 5 from build 154583 on and version 4 up to 152776.
pub fn parse_decks(data: &[u8]) -> Vec<Deck> {
    let decks = parse_version(data, 5);
    if decks.is_empty() { parse_version(data, 4) } else { decks }
}

fn parse_version(data: &[u8], version: u32) -> Vec<Deck> {
    let mut decks = Vec::new();
    let mut position = match find_deck(data, 0, version) {
        Some(p) => p,
        None => return decks,
    };

    while position < data.len() {
        let saved = position;
        let ok = (|| -> std::result::Result<(), ()> {
            let mut r = Reader::from_offset(data, position);
            let next_offset = r.read_u32().map_err(|_| ())?;
            let check = r.read_u32().map_err(|_| ())?;
            if check != version {
                position = find_deck(data, r.pos(), version).ok_or(())?;
                return Err(());
            }
            let deck_id = r.read_u32().map_err(|_| ())?;
            let str_len = r.read_u32().map_err(|_| ())? as usize;
            if str_len > 200 {
                position = find_deck(data, saved + 1, version).ok_or(())?;
                return Err(());
            }
            if r.pos() + str_len * 2 > data.len() {
                return Err(());
            }
            let deck_name =
                decode_utf16le(&data[r.pos()..r.pos() + str_len * 2]).unwrap_or_default();
            r.skip(str_len * 2).map_err(|_| ())?;
            let game_id = r.read_u32().map_err(|_| ())?;
            let is_default = r.read_byte().map_err(|_| ())? != 0;
            if version >= 5 {
                r.skip(1).map_err(|_| ())?; // unknown bool
            }
            let card_count = r.read_u32().map_err(|_| ())?;
            if card_count > 100 {
                position = find_deck(data, saved + 1, version).ok_or(())?;
                return Err(());
            }
            let mut tech_ids = Vec::with_capacity(card_count as usize);
            for _ in 0..card_count {
                tech_ids.push(r.read_u32().map_err(|_| ())?);
            }
            decks.push(Deck {
                name: deck_name,
                deck_id,
                game_id,
                is_default,
                card_count,
                tech_ids,
                card_names: Vec::new(),
            });
            position = saved + next_offset as usize + 6;
            Ok(())
        })();

        if ok.is_err() {
            match find_deck(data, saved + 1, version) {
                Some(p) => position = p,
                None => break,
            }
        }
    }
    decks
}

pub fn assign_decks(players: &mut [Player], all_decks: &[Deck]) {
    if all_decks.is_empty() || players.is_empty() {
        return;
    }
    let mut sorted_indices: Vec<usize> = (0..players.len()).collect();
    sorted_indices.sort_by_key(|&i| players[i].slot_id);

    let mut idx = 0usize;
    for &pi in &sorted_indices {
        let mut player_decks = Vec::new();
        if idx >= all_decks.len() {
            break;
        }
        let mut prev_id = all_decks[idx].deck_id;
        while idx < all_decks.len() {
            let deck = &all_decks[idx];
            if deck.deck_id < prev_id || deck.name == "*" {
                break;
            }
            player_decks.push(deck.clone());
            prev_id = deck.deck_id;
            idx += 1;
        }
        // Skip until deck_id == 0
        while idx < all_decks.len() {
            if all_decks[idx].deck_id == 0 {
                break;
            }
            idx += 1;
        }
        players[pi].decks = player_decks;
    }
}

fn decode_utf16le(data: &[u8]) -> Option<String> {
    let chars: Vec<u16> = data
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16(&chars).ok()
}
