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
pub const VERIFIED_BUILDS: [u32; 44] = [
    132601, 132912, 134624, 135159, 136097, 145897, 149565, 151394, 152776, 154583, 155704,
    158402, 158884, 160787, 161253, 169326, 170418, 174943, 178653, 181902, 185617,
    187932, 192285, 194071, 194799, 197298, 199293, 201020, 201696, 205665, 207050,
    208935, 214822, 224493, 226593, 234693, 254934, 270052, 305820, 357687, 386756, 608133, 608482, 608630,
];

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
