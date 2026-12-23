use clap::Parser;
use aoe3_parser::analysis;
use aoe3_parser::types::ReplayData;

#[derive(Parser)]
#[command(name = "aoe3_parser", version, about = "AoE3:DE replay file parser")]
struct Cli {
    /// Path to the replay file (.age3Yrec)
    file: String,

    /// Output a summary as JSON: players, build orders, shipments, fights, chat, map and winner
    #[arg(long)]
    summary: bool,

    /// Output full JSON, with every order
    #[arg(long)]
    json: bool,

    /// Output the starting map as JSON: terrain, objects and treasures
    #[arg(long)]
    map: bool,

    /// Show build order for all players
    #[arg(long)]
    bo: bool,

    /// Show build order for a specific player (1-indexed)
    #[arg(long)]
    bo_player: Option<usize>,

    /// Enable debug logging
    #[arg(long)]
    debug: bool,
}

fn main() {
    let cli = Cli::parse();

    if cli.debug {
        env_logger::Builder::from_default_env()
            .filter_level(log::LevelFilter::Debug)
            .init();
    } else {
        env_logger::Builder::from_default_env()
            .filter_level(log::LevelFilter::Warn)
            .init();
    }

    let result = match aoe3_parser::parse_replay(&cli.file) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    };

    for warning in &result.warnings {
        eprintln!("Warning: {}", warning);
    }

    if cli.map {
        let state = &result.starting_state;
        println!("{}", serde_json::json!({ "map": result.settings.map_name, "terrain": state.terrain, "state": state }));
    } else if cli.summary {
        println!("{}", aoe3_parser::summary::summary(&result));
    } else if cli.json {
        println!("{}", serde_json::to_string_pretty(&result).unwrap());
    } else if cli.bo || cli.bo_player.is_some() {
        print_build_order(&result, cli.bo_player);
    } else {
        print_replay(&result);
    }
}

fn print_build_order(result: &ReplayData, player_index: Option<usize>) {
    let players = if let Some(idx) = player_index {
        if idx < 1 || idx > result.players.len() {
            eprintln!("Invalid player index {} (game has {} players)", idx, result.players.len());
            return;
        }
        vec![&result.players[idx - 1]]
    } else {
        result.players.iter().collect()
    };

    for (pi, p) in players.iter().enumerate() {
        if players.len() > 1 {
            if pi > 0 { println!(); }
            println!("== {} ({}) ==", p.name, p.civ_name);
        }

        let max_time = (result.duration_seconds * 1000.0) as u32 + 1;
        let bo = analysis::build_order(&result.actions, p.slot_id, max_time);

        for entry in &bo {
            let secs = entry.time / 1000;
            let m = secs / 60;
            let s = secs % 60;
            let label = match entry.action.as_str() {
                "research" => format!("Research {}", entry.name),
                "train" => format!("Train {}", entry.name),
                "build" => format!("Build {}", entry.name),
                "shipment" => format!("Ship {}", entry.name),
                "market" => format!("Market {}", entry.name),
                _ => format!("{} {}", entry.action, entry.name),
            };
            println!("{:02}:{:02} - {}", m, s, label);
        }
    }
}

fn print_replay(r: &ReplayData) {
    println!("{}", "=".repeat(60));
    println!("  AoE3:DE Replay");
    println!("{}", "=".repeat(60));
    println!("  Version  : {} (build {})", r.exe_version, r.build_number);
    println!("  Duration : {}", analysis::format_time(r.duration_seconds));
    println!();

    let s = &r.settings;
    println!("  Map      : {} ({})", s.map_name, s.map_set);
    println!("  Players  : {}", s.num_players);
    println!("  Speed    : {}", s.game_speed);
    if !s.difficulty.is_empty() {
        println!("  Difficulty: {}", s.difficulty);
    }
    let mut opts = Vec::new();
    if s.is_treaty { opts.push("Treaty"); }
    if s.koth { opts.push("KotH"); }
    if s.free_for_all { opts.push("FFA"); }
    if s.blockade { opts.push("Blockade"); }
    if s.trade_monopoly { opts.push("Trade Monopoly"); }
    if !opts.is_empty() {
        println!("  Options  : {}", opts.join(", "));
    }
    println!();

    for p in &r.players {
        let clan = if p.clan.is_empty() { String::new() } else { format!(" [{}]", p.clan) };
        let status = if p.resigned {
            format!(" (resigned at {})", analysis::format_time(p.resign_time as f64 / 1000.0))
        } else {
            String::new()
        };
        let random = if p.civ_was_random { " (random)" } else { "" };
        println!("  Player {}: {}{} -- {}{}{}", p.slot_id, p.name, clan, p.civ_name, random, status);
        if !p.ai_personality.is_empty() {
            println!("    AI: {}", p.ai_personality);
        }
        if !p.homecity_name.is_empty() {
            println!("    Home City: {} (Lv.{})", p.homecity_name, p.homecity_level);
        }
        if p.rating > 0 {
            println!("    Rating: {}", p.rating);
        }
        if !p.decks.is_empty() {
            for d in &p.decks {
                let default = if d.is_default { " [default]" } else { "" };
                println!("    Deck: {}{} ({} cards)", d.name, default, d.card_count);
                if !d.card_names.is_empty() {
                    for name in &d.card_names {
                        println!("      - {}", name);
                    }
                }
            }
        }
    }
    println!();

    let winner = analysis::detect_winner(&r.players, &r.resigns);
    if let Some(w) = winner {
        if let Some(name) = &w.name {
            println!("  Winner: {} (Player {})", name, w.slot_id.unwrap_or(0));
        } else if let Some(surviving) = &w.surviving_players {
            let names: Vec<String> = surviving.iter()
                .filter_map(|p| p.get("name").and_then(|v| v.as_str()).map(String::from))
                .collect();
            println!("  Winning Team: {} ({})", w.team_name.as_deref().unwrap_or(""), names.join(", "));
        }
        println!();
    }

    if !r.chat.is_empty() {
        println!("  Chat ({} messages):", r.chat.len());
        for msg in r.chat.iter().take(30) {
            let t = analysis::format_time(msg.time as f64 / 1000.0);
            println!("    [{}] P{} -> P{}: {}", t, msg.from_id, msg.to_id, msg.message);
        }
        if r.chat.len() > 30 {
            println!("    ... and {} more", r.chat.len() - 30);
        }
        println!();
    }

    if !r.actions.is_empty() {
        println!("  Actions: {} total", r.actions.len());
        for p in &r.players {
            let s = analysis::player_summary(&r.actions, p.slot_id, r.duration_seconds);
            println!("  Player {} ({}): {} actions, {} APM", p.slot_id, p.name, s.total_actions, s.apm);
            for au in &s.age_ups {
                let age = au.get("age").and_then(|v| v.as_str()).unwrap_or("");
                let time_str = au.get("time_str").and_then(|v| v.as_str()).unwrap_or("");
                println!("    Age-up: {} at {}", age, time_str);
            }

            if !s.shipments.is_empty() {
                println!("    Shipments sent ({}):", s.shipments.iter().filter(|x| !x.cancelled).count());
                for sh in &s.shipments {
                    let note = if sh.cancelled { " (cancelled)" } else { "" };
                    println!("      [{}] {}{}", sh.time_str, sh.card, note);
                }
            }

            for (title, counts) in [("Units ordered", &s.trained), ("Buildings placed", &s.built)] {
                if counts.is_empty() { continue; }
                println!("    {title}:");
                let mut sorted: Vec<_> = counts.iter().collect();
                sorted.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
                for (name, count) in sorted {
                    println!("      {}: {}x", name, count);
                }
            }
            println!();
        }
    }

    println!("{}", "=".repeat(60));
}
