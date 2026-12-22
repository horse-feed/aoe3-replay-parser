//! Reads events out of the desync checksums.
//!
//! Every frame has 25 checksums, each a CRC32 (start 0, no final xor) over values the game
//! computed in that frame. A table at the end of the file names the values. Number 16 covers
//! objects: a frame in which one object was removed or created holds `[LABEL, object id]`.
//! Knowing which ids to look for, the frame that removed one of them can be found.

use crate::types::{GameAction, Treasure};
use std::collections::HashMap;

/// What a label without a value adds.
const LABEL: u32 = 0x1402_75E3;

const TABLE: [u32; 256] = {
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

fn add(sum: u32, value: u32) -> u32 {
    (0..4).fold(sum ^ value, |s, _| (s >> 8) ^ TABLE[(s & 255) as usize])
}

/// Checksum 16 of a frame whose only event is about this object.
pub fn object_event(id: u32) -> u32 {
    add(add(0, LABEL), id)
}

/// Finds when each treasure disappeared, which is when it was collected, and who did it: the
/// player who last sent a unit to it, a second or more before, as collecting takes a while.
pub fn mark_collected(treasures: &mut [Treasure], checksums: &[(u32, u32)], actions: &[GameAction]) {
    let mut events: HashMap<u32, u32> = HashMap::new();
    for &(time, sum) in checksums {
        events.insert(sum, time);
    }
    for t in treasures {
        t.collected_ms = events.get(&object_event(t.id)).copied();
        let Some(at) = t.collected_ms else { continue };
        let sent: Vec<&GameAction> = actions.iter()
            .filter(|a| a.time <= at && a.details.get("target_entity_id").and_then(|v| v.as_u64()) == Some(t.id as u64)).collect();
        let last = sent.iter().rev().find(|a| a.time + 1000 <= at).or(sent.last());
        t.collected_by = last.map(|a| a.player_slot_id);
        t.contested = sent.iter().any(|a| a.time + 30_000 > at && Some(a.player_slot_id) != t.collected_by);
    }
}
