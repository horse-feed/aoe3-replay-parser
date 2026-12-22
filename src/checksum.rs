//! Reads events out of the desync checksums.
//!
//! Every frame has 25 checksums, each a CRC32 (start 0, no final xor) over values the game
//! computed in that frame. A table at the end of the file names the values. Number 16 covers
//! objects: a frame in which one object was removed or created holds `[LABEL, object id]`.
//! Knowing which ids to look for, the frame that removed one of them can be found.

use crate::types::{ChatMessage, GameAction, Treasure};
use std::collections::HashMap;

/// What a label without a value adds.
pub(crate) const LABEL: u32 = 0x1402_75E3;

pub(crate) const TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let (mut c, mut bit) = (i as u32, 0);
        while bit < 8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
            bit += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

pub(crate) fn add(sum: u32, value: u32) -> u32 {
    (0..4).fold(sum ^ value, |s, _| (s >> 8) ^ TABLE[(s & 255) as usize])
}

/// Checksum 16 of a frame whose only event is about this object.
pub fn object_event(id: u32) -> u32 {
    add(add(0, LABEL), id)
}

/// Collecting a treasure takes 3.36 s, so later clicks did not win it.
const COLLECTING_MS: u32 = 3350;
/// Clicks of two players this close together make it unclear who came first.
const CONTEST_MS: u32 = 5000;

/// Finds when each treasure disappeared, which is when it was collected, and who did it: the
/// player whom the game names in its message at that moment (it has none for resources), else the
/// one who last sent a unit there in time.
pub fn mark_collected(treasures: &mut [Treasure], checksums: &[(u32, u32)], actions: &[GameAction], chat: &[ChatMessage], players: &[(u32, String)]) {
    let events: HashMap<u32, u32> = checksums.iter().map(|&(time, sum)| (sum, time)).collect();
    for t in treasures {
        t.collected_ms = events.get(&object_event(t.id)).copied();
        let Some(at) = t.collected_ms else { continue };
        let clicks: Vec<(u32, u32)> = actions.iter()
            .filter(|a| a.time <= at && a.details.get("target_entity_id").and_then(|v| v.as_u64()) == Some(t.id as u64))
            .map(|a| (a.time, a.player_slot_id)).collect();
        let named = if t.reward == "resource" { None } else { named_player(chat, players, at) };
        (t.collected_by, t.contested) = match named {
            Some(slot) => (Some(slot), false),
            None => winner(&clicks, at),
        };
    }
}

/// The player who collected a treasure at `at`, from the (time, player) of all clicks on it, and
/// whether another player clicked so shortly before that it may have been them.
fn winner(clicks: &[(u32, u32)], at: u32) -> (Option<u32>, bool) {
    let in_time = &clicks[..clicks.iter().take_while(|c| c.0 + COLLECTING_MS <= at).count()];
    let Some(&(last, slot)) = in_time.last().or(clicks.last()) else { return (None, false) };
    (Some(slot), in_time.iter().any(|c| c.1 != slot && c.0 + CONTEST_MS >= last))
}

/// The only player named in the game's messages around a moment.
fn named_player(chat: &[ChatMessage], players: &[(u32, String)], at: u32) -> Option<u32> {
    let mut found = None;
    for m in chat.iter().filter(|m| m.from_id == 0 && m.time.abs_diff(at) <= 150) {
        let named = |name: &str| !name.is_empty() && m.message.contains(name);
        // "Ann" is not meant when "Anna" is there.
        for (slot, _) in players.iter().filter(|(_, n)| named(n) && !players.iter().any(|(_, o)| o != n && o.contains(n.as_str()) && named(o))) {
            if found.map_or(false, |f| f != *slot) {
                return None;
            }
            found = Some(*slot);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_during_the_collecting_does_not_win() {
        assert_eq!(winner(&[(1_000, 1), (17_500, 2)], 20_000), (Some(1), false));
        assert_eq!(winner(&[(15_000, 1), (16_600, 2)], 20_000), (Some(2), true));
        assert_eq!(winner(&[(10_000, 1), (16_600, 2)], 20_000), (Some(2), false));
        assert_eq!(winner(&[], 20_000), (None, false));
    }

    #[test]
    fn longer_names_win() {
        let chat = [ChatMessage { from_id: 0, to_id: 1, message: "Anna has rescued a Native Scout.".into(), time: 990 }];
        let players = [(1, "Ann".to_string()), (2, "Anna".to_string())];
        assert_eq!(named_player(&chat, &players, 1_000), Some(2));
        assert_eq!(named_player(&chat, &players, 5_000), None);
    }
}
