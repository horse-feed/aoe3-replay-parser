//! Names for ids that the replay itself does not explain. For all others see `game_files`.

pub mod proto_map;
pub mod tech_map;
pub mod small_maps;
pub mod ai_prompt_map;

use ai_prompt_map::AI_PROMPT_NAMES;
pub use proto_map::PROTO_MAP;
pub use tech_map::TECH_MAP;
pub use small_maps::*;

/// Builds whose replays were decoded completely and checked, oldest first.
pub const VERIFIED_BUILDS: [u32; 10] =
    [208935, 214822, 226593, 234693, 270052, 305820, 357687, 386756, 608482, 608630];

pub const NEWEST_KNOWN_BUILD: u32 = VERIFIED_BUILDS[VERIFIED_BUILDS.len() - 1];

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
