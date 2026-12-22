use phf::phf_map;

pub static CIV_MAP: phf::Map<u32, &'static str> = phf_map! {
    1u32 => "Spanish", 2u32 => "British", 3u32 => "French", 4u32 => "Portuguese", 5u32 => "Dutch",
    6u32 => "Russians", 7u32 => "Germans", 8u32 => "Ottomans",
    15u32 => "Haudenosaunee", 16u32 => "Lakota", 17u32 => "Aztecs",
    19u32 => "Japanese", 20u32 => "Chinese", 21u32 => "Indians",
    27u32 => "Inca", 28u32 => "Swedes",
    38u32 => "United States", 39u32 => "Ethiopians", 40u32 => "Hausa", 42u32 => "Mexicans",
    44u32 => "Italians", 45u32 => "Maltese", 46u32 => "Danes", 47u32 => "Poles",
};

pub static GAME_SPEED_MAP: phf::Map<u32, &'static str> = phf_map! {
    0u32 => "Slow", 1u32 => "Normal", 2u32 => "Fast",
};

pub static AGE_MAP: phf::Map<u32, &'static str> = phf_map! {
    0u32 => "Exploration Age", 1u32 => "Commerce Age", 2u32 => "Fortress Age",
    3u32 => "Industrial Age", 4u32 => "Imperial Age", 5u32 => "Post-Imperial Age",
};

pub static DIFFICULTY_MAP: phf::Map<u32, &'static str> = phf_map! {
    0u32 => "Easy", 1u32 => "Standard", 2u32 => "Moderate",
    3u32 => "Hard", 4u32 => "Hardest", 5u32 => "Extreme",
};

pub static COMMAND_NAMES: phf::Map<u32, &'static str> = phf_map! {
    0u32 => "move",
    1u32 => "research",
    2u32 => "train",
    3u32 => "train_build",
    4u32 => "set_gather_point",
    7u32 => "delete",
    9u32 => "stop",
    12u32 => "ability",
    13u32 => "market_trade",
    14u32 => "cancel",
    16u32 => "resign",
    18u32 => "garrison",
    19u32 => "tribute",
    23u32 => "wall_to_gate_transform",
    25u32 => "change_mode",
    34u32 => "town_bell",
    35u32 => "auto_scout",
    37u32 => "control_group",
    41u32 => "ai_chat",
    44u32 => "cheat",
    46u32 => "production_queue",
    48u32 => "ransom_confirm",
    53u32 => "set_stance",
    57u32 => "set_trade_route_resource",
    58u32 => "auto_repair",
    61u32 => "set_shipment_point",
    62u32 => "trigger_ability",
    63u32 => "triggered_spawn",
    64u32 => "trade_monopoly",
    66u32 => "deck_select",
    67u32 => "move_all_military",
    71u32 => "sell_livestock",
    72u32 => "chaos_ability_tokens",
    73u32 => "toggle_garrison_mode",
    78u32 => "pay_foundation",
    79u32 => "build_tp_socket",
    80u32 => "lombard_deposit",
};
