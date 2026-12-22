//! Names for the ids in a replay. What depends on the game build is in `builds`.

pub mod builds;
pub mod proto_map;
pub mod tech_map;
pub mod small_maps;
pub mod proto_command_map;
pub mod ai_prompt_map;
pub mod federal_card_map;

use ai_prompt_map::AI_PROMPT_NAMES;
pub use federal_card_map::federal_cards;
pub use builds::{NEWEST_KNOWN_BUILD, VERIFIED_BUILDS};
pub use proto_map::PROTO_MAP;
pub use tech_map::TECH_MAP;
pub use proto_command_map::PROTO_COMMAND_MAP;
pub use small_maps::*;

pub fn command_name(id: u32) -> &'static str {
    COMMAND_NAMES.get(&id).copied().unwrap_or("unknown")
}

pub fn proto_name(id: u32) -> String {
    PROTO_MAP.get(&id).map(|s| s.to_string()).unwrap_or_else(|| format!("proto_{}", id))
}

pub fn tech_name(id: u32) -> String {
    TECH_MAP.get(&id).map(|s| s.to_string()).unwrap_or_else(|| format!("tech_{}", id))
}

/// AI chat prompt name for cmd 41 (ai_chat). Index into the chatsets.xml
/// first-appearance table; build-dependent.
pub fn ai_prompt_name(id: u32) -> String {
    AI_PROMPT_NAMES
        .get(id as usize)
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("prompt_{}", id))
}

/// Up to here the ability list is the same in every build seen (234693 to 386756).
const LAST_STABLE_ABILITY: u32 = 133;

/// (ability, unit it belongs to) for a cmd 12 command_index: its position in
/// abilities.xml. None for later entries of builds whose list is not known.
pub fn ability(build_number: u32, index: u32) -> Option<(&'static str, &'static str)> {
    let tables = builds::exact(build_number)
        .or((build_number < 386756 && index <= LAST_STABLE_ABILITY).then(|| builds::nearest(build_number)))?;
    tables.abilities.get(index as usize).copied()
}

/// Name of a power_id, set only by AI players: its position in powers.xml.
pub fn power_name(build_number: u32, id: u32) -> Option<&'static str> {
    builds::exact(build_number)?.powers.get(id as usize).copied()
}

/// Internal civ name, natives included (civs.xml, counted from 1). Ids up to 45
/// are the same in all known builds; build 608630 inserts civs after that.
pub fn civ_internal_name(build_number: u32, id: u32) -> Option<&'static str> {
    let tables = builds::exact(build_number).or((id <= 45).then(|| builds::nearest(build_number)))?;
    tables.civs.get((id as usize).checked_sub(1)?).copied()
}

/// Place of a home city card in the order that shipment commands count in.
pub fn hc_card_rank(build_number: u32, civ_id: u32, card_name: &str) -> Option<u16> {
    (builds::nearest(build_number).cards)(civ_id)?.get(card_name.to_ascii_lowercase().as_str()).copied()
}

/// The nation a revolution technology leads to ("-" for back home) and the milliseconds it takes.
pub fn revolution(build_number: u32, tech: &str) -> Option<(&'static str, u32)> {
    builds::nearest(build_number).revolutions.iter().find(|r| r.0 == tech).map(|r| (r.1, r.2 * 1000))
}

/// The cards a civ has after a revolution to this nation, in the order that shipment commands count in.
pub fn revolt_deck(build_number: u32, civ_id: u32, nation: &str) -> Option<Vec<&'static str>> {
    let decks = builds::nearest(build_number).revolt_decks;
    let of = |n: &str| decks.iter().find(|d| d.0 == civ_id && d.1 == n);
    let mut cards = of(nation).or_else(|| of(""))?.2.to_vec();
    cards.sort_by_key(|c| hc_card_rank(build_number, civ_id, c).unwrap_or(u16::MAX));
    Some(cards)
}

/// Name for a cmd 25 mode_id: its position in protounitcommands.xml.
pub fn proto_command_name(id: u32) -> String {
    PROTO_COMMAND_MAP.get(&id).map(|s| s.to_string()).unwrap_or_else(|| format!("command_{}", id))
}
