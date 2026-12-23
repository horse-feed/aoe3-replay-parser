//! Parser for Age of Empires III: Definitive Edition replays (.age3Yrec).
//!
//! `parse_replay` reads a file and `parse_bytes` a buffer. `analysis` turns the
//! recorded orders into build orders and summaries. The format is described in
//! `spec/REPLAY_FORMAT.md` and, for programs, `spec/replay_format.json`.
//!
//! The format changes with game patches. One parser reads all known builds, listed
//! in `lookup::VERIFIED_BUILDS`; `ReplayData::warnings` says when a replay is from another one.

pub mod error;
pub mod binary;
pub mod types;
pub mod decompress;
pub mod ground;
pub mod header;
pub mod deck;
pub mod team;
pub mod chat;
pub mod command;
pub mod name_table;
pub mod game_files;
pub mod lookup;
pub mod analysis;
pub mod shipment;
pub mod summary;
pub mod fights;
pub mod checksum;
pub mod tech_checksum;
pub mod trade_income;
pub mod unit_checksum;
pub mod build_checksum;
pub mod map_state;

use error::Result;
use types::*;
use lookup::*;
use std::collections::HashMap;

/// Read and parse a replay file (.age3Yrec).
pub fn parse_replay(path: impl AsRef<std::path::Path>) -> Result<ReplayData> {
    parse_bytes(&std::fs::read(path)?)
}

/// Parse a replay from the contents of its file.
pub fn parse_bytes(file: &[u8]) -> Result<ReplayData> {
    parse_altered(file, |_| ())
}

/// The same, but `alter` may change the data before anything is proven with the checksums of units: for tests by chance.
#[doc(hidden)]
pub fn parse_altered(file: &[u8], alter: impl FnOnce(&mut ReplayData)) -> Result<ReplayData> {
    let data = decompress::decompress(file)?;
    let mut result = ReplayData::default();
    let expected = file.get(4..8).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap())) as usize;
    if data.len() < expected {
        result.warnings.push(format!(
            "the file is incomplete: {:.0}% of the recording is there, so the end of the game is missing", 100.0 * data.len() as f64 / expected as f64
        ));
    }

    let (_, fmt_version) = header::read_format_version(&data)?;
    result.rec_format_version = fmt_version;

    let (_, exe_ver, build_num) = header::read_game_version(&data, fmt_version)?;
    result.exe_version = exe_ver;
    result.build_number = build_num;

    // Game settings
    let fields = header::parse_settings(&data, 0);
    populate_settings(&mut result.settings, &fields);
    populate_players(&mut result.players, &fields, &result.settings);

    // Fallback for single-player recordings: they have no key-value settings
    // table, so player data must come from the binary "BP" player blocks.
    if result.players.is_empty() {
        for bp in header::parse_bp_players(&data) {
            // Skip Mother Nature / Gaia (slot 0, player_type 3).
            if bp.slot_id == 0 || bp.player_type == 3 {
                continue;
            }
            let player = Player {
                slot_id: bp.slot_id,
                name: bp.name,
                civ_id: bp.civ_id,
                civ_name: CIV_MAP.get(&bp.civ_id)
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("Unknown ({})", bp.civ_id)),
                is_ai: bp.player_type == 1,
                team_id: -1,
                ..Default::default()
            };
            result.players.push(player);
        }
        if result.settings.num_players == 0 {
            result.settings.num_players = result.players.len() as u32;
        }
    }

    // Decks
    let all_decks = deck::parse_decks(&data);
    deck::assign_decks(&mut result.players, &all_decks);

    // Teams
    result.teams = team::parse_teams(&data);
    for team in &result.teams {
        for &member_slot in &team.members {
            for player in result.players.iter_mut() {
                if player.slot_id == member_slot {
                    player.team_id = team.id as i32;
                    player.team_name = team.name.clone();
                }
            }
        }
    }

    // Chat
    let (_, initial_chat) = chat::parse_initial_chat(&data);
    result.chat.extend(initial_chat);

    // Command stream
    let build: u32 = result.build_number.parse().unwrap_or(0);
    let mut files = game_files::GameFiles::read(&data);
    if !files.complete() {
        files = game_files::GameFiles::old();
        result.warnings.push("this replay is from a build that did not store the game's data files yet: some shipments may have the name of another card".into());
    }
    let (duration_ms, cmd_chat, cmd_resigns, cmd_actions, recorder_view, object_checksums, tech_checksums, world_checksums, shots, dropped_frames) = command::parse_commands(&data, build, &files)?;
    if dropped_frames > 0 {
        result.warnings.push(format!(
            "{dropped_frames} frames could not be read to the end, so commands may be missing"
        ));
    }
    if build > NEWEST_KNOWN_BUILD {
        result.warnings.push(format!(
            "game build {build} is newer than the newest one checked ({NEWEST_KNOWN_BUILD}): commands may be missing or wrong"
        ));
    } else if !VERIFIED_BUILDS.contains(&build) {
        result.warnings.push(format!(
            "game build {build} has not been checked: commands may be missing or wrong"
        ));
    }
    result.chat.extend(cmd_chat);
    result.resigns = cmd_resigns;
    result.actions = cmd_actions;
    result.recorder_view = recorder_view;
    result.object_checksums = object_checksums;
    result.tech_checksums = tech_checksums;
    result.world_checksums = world_checksums;
    result.shots = shots;

    // Resolve IDs using embedded name tables
    let (replay_proto, replay_tech) = name_table::extract_name_tables(&data);
    let mut merged_tech: HashMap<u32, String> = TECH_MAP.entries().map(|(&k, &v)| (k, v.to_string())).collect();
    for (k, v) in &replay_tech {
        merged_tech.insert(*k, v.clone());
    }
    let mut merged_proto: HashMap<u32, String> = PROTO_MAP.entries().map(|(&k, &v)| (k, v.to_string())).collect();
    for (k, v) in &replay_proto {
        merged_proto.insert(*k, v.clone());
    }

    match map_state::parse_starting_state(&data, &merged_proto, &replay_tech) {
        Ok(state) => result.starting_state = state,
        Err(e) => result.warnings.push(format!("starting map not read: {e}")),
    }
    let names: Vec<_> = result.players.iter().map(|p| (p.slot_id, p.name.clone())).collect();
    checksum::mark_collected(&mut result.starting_state.treasures, &result.object_checksums, &result.actions, &result.chat, &names);
    result.settings.map_file = map_state::map_name(&data).unwrap_or_default();
    if result.settings.map_name.is_empty() {
        result.settings.map_name = result.settings.map_file.clone();
    }
    result.resumed_at_ms = data.get(4..8).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));

    // Match on command ids: the display names have changed before, which
    // silently disabled this step for cmd 3.
    for action in result.actions.iter_mut() {
        let d = &mut action.details;
        match action.command_id {
            1 => resolve_name(d, "tech_id", "tech_name", &merged_tech, "tech"),
            2 | 3 | 63 => resolve_name(d, "proto_id", "proto_name", &merged_proto, "proto"),
            23 => resolve_name(d, "target_proto_id", "target_proto_name", &merged_proto, "proto"),
            57 => {
                resolve_name(d, "crate_proto_id", "crate_proto_name", &merged_proto, "proto");
                let resource = d.get("crate_proto_name").and_then(|v| v.as_str()).and_then(crate_resource);
                if let Some(resource) = resource {
                    d.insert("resource_name".into(), resource.into());
                }
            }
            66 if d.contains_key("card_name") => {
                resolve_name(d, "card_id", "card_name", &merged_tech, "tech")
            }
            _ => {}
        }
    }

    // An AI player starts with an empty deck and adds its cards one by one.
    for a in result.actions.iter().filter(|a| a.command_id == 66 && a.details.contains_key("card_name")) {
        let field = |key: &str| a.details.get(key).and_then(|v| v.as_u64());
        let (Some(deck_id), Some(card)) = (field("deck_id"), field("card_id")) else { continue };
        let Some(player) = result.players.iter_mut().find(|p| p.slot_id == a.player_slot_id && p.is_ai) else { continue };
        if let Some(deck) = player.decks.iter_mut().find(|d| d.deck_id as u64 == deck_id && d.card_count == 0) {
            if !deck.tech_ids.contains(&(card as u32)) {
                deck.tech_ids.push(card as u32);
            }
        }
    }

    // Resolve deck card names
    for player in result.players.iter_mut() {
        for deck in player.decks.iter_mut() {
            deck.card_count = deck.tech_ids.len() as u32;
            deck.card_names = deck.tech_ids.iter()
                .map(|tid| merged_tech.get(tid).cloned().unwrap_or_else(|| format!("tech_{}", tid)))
                .collect();
        }
        // The cards of an Italian Basilica are stored like a deck, after those of the Italian.
        player.decks.retain(|d| !d.card_names.first().is_some_and(|n| n.starts_with("DEBasilicaShip")));
    }

    map_state::find_decks_in_play(&mut result.starting_state.players, &result.players);
    shipment::resolve_shipment_cards(&files, &result.players, &result.starting_state.players, &merged_tech, &mut result.actions);
    for a in result.actions.iter_mut().filter(|a| a.command_id == 1) {
        let Some(name) = a.details.get("tech_name").and_then(|v| v.as_str()).map(str::to_string) else { continue };
        if let Some(ms) = files.research_ms(&name) {
            a.details.insert("research_ms".into(), ms.into());
        }
        let Some(tech) = files.technology(&name) else { continue };
        if !tech.ages.is_empty() {
            a.details.insert("reaches_ages".into(), tech.ages.clone().into());
        }
        if let Some(nation) = tech.nation.as_ref().filter(|n| *n != "-") {
            a.details.insert("revolution".into(), nation.clone().into());
        }
    }
    result.files = files;
    tech_checksum::mark_done(&mut result, &name_table::units_and_types(&data));
    alter(&mut result);
    let mut production = Vec::new();
    if let Some(mut frames) = unit_checksum::Frames::new(&result.world_checksums, &result.shots) {
        let orders = build_checksum::find(&result, &frames, 0);
        build_checksum::mark(&mut result.actions, &orders.verdicts);
        frames.know(&orders);
        result.trade_income = trade_income::find(&result, &mut frames);
        (production, result.sites) = unit_checksum::find_all(&result, frames);
        let sites = std::mem::take(&mut result.sites);
        ground::mark(&mut result.actions, &sites);
        result.sites = sites;
        let made = production.iter().map(|p| p.1.time_ms).collect();
        let beside = build_checksum::placed_beside(&result, &orders.open, &made);
        build_checksum::mark(&mut result.actions, &beside);
    }
    for (slot, made) in production {
        if let Some(player) = result.players.iter_mut().find(|p| p.slot_id == slot) {
            player.production.push(made);
        }
    }

    // Mark resigned players
    for resign in &result.resigns {
        for player in result.players.iter_mut() {
            if player.slot_id == resign.slot_id {
                player.resigned = true;
                player.resign_time = resign.time;
            }
        }
    }

    result.duration_seconds = duration_ms as f64 / 1000.0;

    // Observer map detection
    if data.len() > 30 {
        result.viewpoint = data[30];
    }
    result.is_observer_map = binary::search(&data, b"_FeatureLoader", 0).is_some()
        && binary::search(&data, b"_ConstantLoader", 0).is_some();

    Ok(result)
}

/// Set `name_key` from the id in `id_key`, if present.
fn resolve_name(
    d: &mut HashMap<String, serde_json::Value>,
    id_key: &str,
    name_key: &str,
    names: &HashMap<u32, String>,
    fallback: &str,
) {
    if let Some(id) = d.get(id_key).and_then(|v| v.as_u64()) {
        let name = names.get(&(id as u32)).cloned().unwrap_or_else(|| format!("{}_{}", fallback, id));
        d.insert(name_key.into(), name.into());
    }
}

/// Resource delivered by a trade route crate, from its proto name.
fn crate_resource(crate_name: &str) -> Option<&'static str> {
    [("Food", "food"), ("Wood", "wood"), ("Coin", "coin"), ("XP", "xp")]
        .iter()
        .find(|(key, _)| crate_name.contains(key))
        .map(|&(_, resource)| resource)
}

fn get_str(fields: &HashMap<String, serde_json::Value>, key: &str) -> String {
    match fields.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

fn get_u32(fields: &HashMap<String, serde_json::Value>, key: &str) -> u32 {
    match fields.get(key) {
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0) as u32,
        _ => 0,
    }
}

fn get_bool(fields: &HashMap<String, serde_json::Value>, key: &str) -> bool {
    match fields.get(key) {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0) != 0,
        _ => false,
    }
}

fn populate_settings(s: &mut GameSettings, fields: &HashMap<String, serde_json::Value>) {
    s.game_name = get_str(fields, "gamename");
    s.map_name = {
        let name = get_str(fields, "gamemapname");
        if name.is_empty() { get_str(fields, "gamefilename") } else { name }
    };
    s.map_set = get_str(fields, "gamefilenameext");
    s.map_crc = get_u32(fields, "gamefilecrc");
    s.num_players = get_u32(fields, "gamenumplayers");
    s.difficulty_id = get_u32(fields, "gamedifficulty");
    s.difficulty = if !fields.contains_key("gamedifficulty") { String::new() } else { DIFFICULTY_MAP.get(&s.difficulty_id)
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Unknown ({})", s.difficulty_id)) };
    s.game_speed_id = get_u32(fields, "gamespeed");
    if s.game_speed_id == 0 && !fields.contains_key("gamespeed") { s.game_speed_id = 1; }
    s.game_speed = if !fields.contains_key("gamespeed") { String::new() } else { GAME_SPEED_MAP.get(&s.game_speed_id)
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Unknown ({})", s.game_speed_id)) };
    s.starting_age_id = get_u32(fields, "gamestartingage");
    s.starting_age = if !fields.contains_key("gamestartingage") { String::new() } else { AGE_MAP.get(&s.starting_age_id)
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Unknown ({})", s.starting_age_id)) };
    s.ending_age_id = {
        let v = get_u32(fields, "gameendingage");
        if v == 0 && !fields.contains_key("gameendingage") { 4 } else { v }
    };
    s.ending_age = AGE_MAP.get(&s.ending_age_id)
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("Unknown ({})", s.ending_age_id));
    s.allow_cheats = get_bool(fields, "gameallowcheats");
    s.blockade = get_bool(fields, "gameblockade");
    // "gamestartwithtreaty" is set in games without a treaty too.
    s.treaty_minutes = get_u32(fields, "gamenorush");
    s.is_treaty = s.treaty_minutes > 0;
    s.trade_monopoly = get_bool(fields, "gametrademonopoly");
    s.free_for_all = get_bool(fields, "gamefreeforall");
    s.koth = get_bool(fields, "gamekoth");
    s.game_type = get_u32(fields, "gametype");
    s.latency = get_u32(fields, "gamelatency");
    s.map_resources = get_u32(fields, "gamemapresources");
    s.random_seed = get_u32(fields, "gamerandomseed");
    s.record_game = get_bool(fields, "gamerecordgame");
    s.restrict_pause = get_bool(fields, "gamerestrictpause");
    s.host_time = get_u32(fields, "gamehosttime");
}

fn populate_players(players: &mut Vec<Player>, fields: &HashMap<String, serde_json::Value>, settings: &GameSettings) {
    for i in 1..=settings.num_players {
        let p = format!("gameplayer{}", i);
        let civ_id = get_u32(fields, &format!("{}civ", p));
        let player = Player {
            slot_id: get_u32(fields, &format!("{}id", p)),
            name: get_str(fields, &format!("{}name", p)),
            clan: get_str(fields, &format!("{}clan", p)),
            civ_id,
            civ_name: CIV_MAP.get(&civ_id)
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("Unknown ({})", civ_id)),
            civ_was_random: get_bool(fields, &format!("{}civwasrandom", p)),
            color: get_u32(fields, &format!("{}color", p)),
            team_id: -1,
            team_name: String::new(),
            explorer_name: get_str(fields, &format!("{}explorername", p)),
            explorer_skin_id: get_u32(fields, &format!("{}explorerskinid", p)),
            is_ai: !get_str(fields, &format!("{}aipersonality", p)).is_empty(),
            ai_personality: get_str(fields, &format!("{}aipersonality", p)),
            avatar_id: get_str(fields, &format!("{}avatarid", p)),
            handicap: get_u32(fields, &format!("{}handicap", p)),
            homecity_name: get_str(fields, &format!("{}homecityname", p)),
            homecity_level: get_u32(fields, &format!("{}hclevel", p)),
            homecity_filename: get_str(fields, &format!("{}hcfilename", p)),
            rating: get_u32(fields, &format!("{}rating", p)),
            power_rating: get_u32(fields, &format!("{}powerrating", p)),
            total_xp: get_u32(fields, &format!("{}totalxp", p)),
            win_ratio: get_u32(fields, &format!("{}winratio", p)),
            ..Default::default()
        };
        players.push(player);
    }
}
