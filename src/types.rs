use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Default)]
pub struct Deck {
    pub name: String,
    pub deck_id: u32,
    pub game_id: u32,
    pub is_default: bool,
    pub card_count: u32,
    pub tech_ids: Vec<u32>,
    pub card_names: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Player {
    pub slot_id: u32,
    pub name: String,
    pub clan: String,
    pub civ_id: u32,
    pub civ_name: String,
    pub civ_was_random: bool,
    pub color: u32,
    pub team_id: i32,
    pub team_name: String,
    pub explorer_name: String,
    pub explorer_skin_id: u32,
    pub is_ai: bool,
    /// Not recorded in single-player games.
    pub ai_personality: String,
    pub avatar_id: String,
    pub handicap: u32,
    pub homecity_name: String,
    pub homecity_level: u32,
    pub homecity_filename: String,
    pub rating: u32,
    pub power_rating: u32,
    pub total_xp: u32,
    pub win_ratio: u32,
    pub decks: Vec<Deck>,
    pub resigned: bool,
    pub resign_time: u32,
    /// Units that were certainly made for the player. Many more were made than are listed.
    pub production: Vec<Production>,
}

/// Units that came out of a building together, proven by a checksum.
#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct Production {
    pub time_ms: u32,
    /// Internal name.
    pub unit: String,
    pub count: u32,
    /// `trained`, `shipment`, `free` for units that nobody ordered (from the building, a technology or the civ), or `unclear`
    /// if it can be either: Italians get a villager with each technology.
    pub source: &'static str,
    /// The building they came out of, if its id is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub building_id: Option<u32>,
    /// The card, for a shipment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ChatMessage {
    pub from_id: u32,
    pub to_id: u32,
    pub message: String,
    pub time: u32,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct GameSettings {
    pub game_name: String,
    /// In the language of the host. For a random map from a list, the name of the list.
    pub map_name: String,
    /// The map that was played, by the name of its file.
    pub map_file: String,
    pub map_set: String,
    pub map_crc: u32,
    pub num_players: u32,
    pub difficulty: String,
    pub difficulty_id: u32,
    pub game_speed: String,
    pub game_speed_id: u32,
    pub starting_age: String,
    pub starting_age_id: u32,
    pub ending_age: String,
    pub ending_age_id: u32,
    pub allow_cheats: bool,
    pub blockade: bool,
    pub is_treaty: bool,
    /// Minutes without fighting at the start, 0 without a treaty.
    pub treaty_minutes: u32,
    pub trade_monopoly: bool,
    pub free_for_all: bool,
    pub koth: bool,
    pub game_type: u32,
    pub latency: u32,
    pub map_resources: u32,
    pub random_seed: u32,
    pub record_game: bool,
    pub restrict_pause: bool,
    pub host_time: u32,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct GameAction {
    pub time: u32,
    pub player_slot_id: u32,
    pub command_id: u32,
    pub command_name: String,
    /// Entities that were selected, i.e. the units or building given the order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub selected_ids: Vec<u32>,
    pub details: HashMap<String, serde_json::Value>,
    /// Exact x and z of a building placed; the details have them rounded.
    #[serde(skip)]
    pub place: Option<[f32; 2]>,
    /// Height of the click and direction (x, y, z) of a building placed, exact.
    #[serde(skip)]
    pub height_and_facing: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Resign {
    pub slot_id: u32,
    pub time: u32,
    /// The player's connection ended, which the others report, instead of a resignation.
    pub dropped_out: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Team {
    pub id: u32,
    pub name: String,
    pub members: Vec<u32>,
}

/// Point on the ground the camera is centred on, and the camera's height.
#[derive(Debug, Clone, Serialize, Default)]
pub struct CameraMove {
    pub time: u32,
    pub x: f64,
    pub z: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Selection {
    pub time: u32,
    pub ids: Vec<u32>,
}

/// What the player who recorded the game was looking at and had selected.
/// Entries are written on change. The camera starts at its first full position.
#[derive(Debug, Clone, Serialize, Default)]
pub struct RecorderView {
    pub camera: Vec<CameraMove>,
    pub selections: Vec<Selection>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct StartObject {
    pub id: u32,
    /// Player slot; 0 is nature.
    pub owner: u32,
    pub proto_id: u32,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// The same, exact.
    #[serde(skip)]
    pub position: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Treasure {
    pub id: u32,
    /// Name in the game's treasure list (nuggets.xml).
    pub name: String,
    pub object: String,
    pub reward: String,
    /// Set when the reward is a resource.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    pub amount: f64,
    pub guardians: Vec<String>,
    pub x: f64,
    pub z: f64,
    /// Game time at which it was collected, if seen in the checksums.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collected_ms: Option<u32>,
    /// Slot of the player who did it: named by the game, or else whose unit was last sent to it in time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collected_by: Option<u32>,
    /// Another player sent a unit to it at most 5 s before `collected_by` did, so it may have been them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub contested: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Stockpile {
    pub coin: f64,
    pub wood: f64,
    pub food: f64,
    pub xp: f64,
    pub shipments: f64,
    pub export: f64,
    pub influence: f64,
}

/// A tech that was researched or available when recording started. Techs that
/// something else must unlock first are left out.
#[derive(Debug, Clone, Serialize, Default)]
pub struct StartingTech {
    pub id: u32,
    pub name: String,
    pub researched: bool,
    /// What it costs this player.
    pub cost: Stockpile,
}

/// A player when recording started.
#[derive(Debug, Clone, Serialize, Default)]
pub struct StartingPlayer {
    pub slot_id: u32,
    pub age: u32,
    pub population: u32,
    pub population_cap: u32,
    pub resources: Stockpile,
    /// Bonus or penalty on what the player gathers; 1.0 is none. The easiest AI
    /// gets 0.3 and the hardest 1.3.
    pub handicap: f64,
    /// Total XP at which the last shipment came and the next one will.
    pub last_shipment_xp: f64,
    pub next_shipment_xp: f64,
    /// Card tech ids of the deck in play, if one was already chosen, as in a
    /// resumed game. Otherwise the player picks one with cmd 66.
    pub deck_in_play: Option<Vec<u32>>,
    /// Card lists of the home city, stored decks and the one in play together.
    #[serde(skip)]
    pub card_lists: Vec<Vec<u32>>,
    pub techs: Vec<StartingTech>,
    /// Ids of all techs that already differ from the game's tech tree for this player.
    #[serde(skip)]
    pub changed_techs: Vec<u32>,
}

/// The ground, as a grid of square tiles. Grids run along z first:
/// tile (x, z) is at `x * tiles_z + z`, corner (x, z) at `x * (tiles_z + 1) + z`.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Terrain {
    pub tile_size: f64,
    pub tiles_x: u32,
    pub tiles_z: u32,
    pub terrain_names: Vec<String>,
    /// Index into `terrain_names` per tile.
    pub terrain: Vec<u16>,
    pub water_names: Vec<String>,
    /// Index into `water_names` per tile, -1 for land.
    pub water: Vec<i16>,
    /// Height per tile corner.
    pub heights: Vec<f32>,
    /// The same, exact.
    #[serde(skip)]
    pub exact_heights: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TradeRoute {
    /// Look of the route, such as "dirt", "snow" or "water".
    pub kind: String,
    /// The [x, z] points it runs through.
    pub points: Vec<[f64; 2]>,
}

/// The map when recording started.
#[derive(Debug, Clone, Serialize, Default)]
pub struct StartingState {
    /// Map size in the units used by all coordinates.
    pub size_x: f64,
    pub size_z: f64,
    pub players: Vec<StartingPlayer>,
    /// Left out of the full JSON for its size; the `--map` option prints it.
    #[serde(skip)]
    pub terrain: Terrain,
    pub objects: Vec<StartObject>,
    pub treasures: Vec<Treasure>,
    pub trade_routes: Vec<TradeRoute>,
}

/// What a trade route paid to a player in one visit, proven by a checksum.
#[derive(Debug, Clone, Serialize, Default)]
pub struct TradeIncome {
    pub time_ms: u32,
    pub player_slot_id: u32,
    /// Number of the route in `starting_state.trade_routes`.
    pub route: u32,
    pub resource: String,
    pub amount: f32,
    /// The player had ordered a Trading Post at this route before.
    #[serde(skip)]
    pub had_post: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ReplayData {
    pub rec_format_version: u32,
    pub exe_version: String,
    pub build_number: String,
    pub settings: GameSettings,
    pub players: Vec<Player>,
    pub teams: Vec<Team>,
    pub chat: Vec<ChatMessage>,
    pub resigns: Vec<Resign>,
    pub actions: Vec<GameAction>,
    pub recorder_view: RecorderView,
    /// Time and value of checksum 16, objects, in frames where it is not 0.
    #[serde(skip)]
    pub object_checksums: Vec<(u32, u32)>,
    /// Time and value of checksum 7, techs, of every frame.
    #[serde(skip)]
    pub tech_checksums: Vec<(u32, u32)>,
    /// Time and values of checksums 6, world, and 16, objects, of every frame.
    #[serde(skip)]
    pub world_checksums: Vec<(u32, u32, u32)>,
    /// Whether checksum 17, shots in the air, is not 0, of every frame.
    #[serde(skip)]
    pub shots: Vec<bool>,
    pub starting_state: StartingState,
    pub trade_income: Vec<TradeIncome>,
    /// Buildings that change the ground, with when their construction began and ended if that was seen.
    #[serde(skip)]
    pub sites: Vec<crate::ground::Site>,
    /// The game's own data files, as the replay contains them.
    #[serde(skip)]
    pub files: crate::game_files::GameFiles,
    /// Game time at which a game resumed from a save starts, else 0. Command
    /// times count from there.
    pub resumed_at_ms: u32,
    pub duration_seconds: f64,
    pub viewpoint: u8,
    pub is_observer_map: bool,
    /// Reasons to distrust part of the result. Empty for a clean parse.
    pub warnings: Vec<String>,
}
