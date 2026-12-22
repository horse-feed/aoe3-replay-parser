//! Checks against your own replays. Set AOE3_REPLAY_DIR to a folder of .age3Yrec
//! files (searched with its subfolders) and run:
//!
//!     cargo test --release --test corpus -- --ignored
//!
//! Every replay is decoded twice, by the parser and from spec/replay_format.json
//! alone. Both must reach the end without a gap and agree on every command.

mod common;

use aoe3_parser::command::find_stream_start;
use aoe3_parser::{decompress::decompress, parse_bytes, types::ReplayData};
use common::{hex, record, spec, Reader};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("age3yrec")) {
            out.push(path);
        }
    }
}

/// Commands as the spec alone reads them, with their game time.
fn read_with_spec(spec: &Value, data: &[u8], build: u64) -> Result<Vec<(u64, Map<String, Value>)>, String> {
    let stream = &spec["command_stream"];
    let start = find_stream_start(data).ok_or("no command stream")?;
    let mut r = Reader { data, pos: start + stream["start"]["first_frame_flags_at"].as_u64().unwrap() as usize };
    let (mut time, mut commands, mut first) = (0, Vec::new(), true);
    while first || data[r.pos..].starts_with(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 25, 0, 0, 0]) {
        if !first {
            record(spec, &stream["frame_header"], &mut r, build, Map::new())?;
            if r.pos == data.len() {
                break;
            }
        }
        let at = r.pos;
        let mut frame = record(spec, &stream["frame"], &mut r, build, Map::new()).map_err(|e| format!("frame at {at}: {e}"))?;
        if !first {
            time += frame["elapsed_ms"].as_u64().unwrap();
        }
        first = false;
        if let Some(Value::Array(list)) = frame.remove("commands") {
            commands.extend(list.into_iter().map(|c| match c {
                Value::Object(c) => (time, c),
                _ => unreachable!(),
            }));
        }
    }
    if r.pos != data.len() {
        return Err(format!("no frame at {}, {} bytes before the end", r.pos, data.len() - r.pos));
    }
    Ok(commands)
}

/// Fields with the same name must have the same value. Returns how many were compared.
fn compare(ours: &Value, spec: &Map<String, Value>, id: u32) -> Result<usize, String> {
    let mut compared = 0;
    for (key, a) in ours.as_object().unwrap() {
        let Some(b) = spec.get(key) else { continue };
        // A ground move takes its place from the prefix, and an AI's mode is left out.
        if (id == 0 && spec["target_entity_id"] == json!(u32::MAX) && "xyz".contains(key.as_str()))
            || (id == 25 && spec["prefix"] != json!(0xFFFF)) {
            continue;
        }
        let same = match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) if id == 13 && key == "amount" => (a - b.abs()).abs() <= 0.5,
            (Some(a), Some(b)) => (a - b).abs() <= 0.0051,
            _ => match a {
                Value::Bool(flag) => b.as_u64() == Some(*flag as u64),
                _ => a == b,
            },
        };
        if !same {
            return Err(format!("{key}: parser {a}, spec {b}"));
        }
        compared += 1;
    }
    Ok(compared)
}

/// Every value must be one the spec lists as seen, where it has such a list.
fn seen_values(spec: &Value, c: &Map<String, Value>) -> Result<(), String> {
    let command = spec["commands"].as_array().unwrap().iter().find(|s| s["id"] == c["command_id"]).unwrap();
    for field in spec["command_prefix"].as_array().unwrap().iter().chain(command["payload"].as_array().unwrap()) {
        let name = field["name"].as_str().unwrap();
        let (Some(list), Some(value)) = (field.get("seen"), c.get(name)) else { continue };
        if !list.as_array().unwrap().iter().any(|v| v.as_f64() == value.as_f64()) {
            return Err(format!("{} {name}: {value} is not in the spec's list of seen values", command["name"]));
        }
    }
    if c["command_code"] != c["command_id"] {
        return Err(format!("command_code {} of command {}", c["command_code"], c["command_id"]));
    }
    Ok(())
}

fn check(spec: &Value, path: &Path, examples: &Mutex<BTreeMap<(u32, u64), Value>>) -> Result<(String, usize, usize), String> {
    let file = std::fs::read(path).map_err(|e| e.to_string())?;
    let r: ReplayData = parse_bytes(&file).map_err(|e| e.to_string())?;
    // Old builds always get the warning about card names. It says nothing about the commands, which are compared here.
    let warnings: Vec<_> = r.warnings.iter().filter(|w| !w.contains("did not store the game's data files")).collect();
    if !warnings.is_empty() {
        return Err(format!("{warnings:?}"));
    }
    if r.players.is_empty() || r.starting_state.objects.is_empty() {
        return Err("no players or no starting map".into());
    }
    let data = decompress(&file).map_err(|e| e.to_string())?;
    let build = r.build_number.parse().map_err(|_| "no build number")?;
    let commands = read_with_spec(spec, &data, build)?;
    if commands.len() != r.actions.len() {
        return Err(format!("parser {} commands, spec {}", r.actions.len(), commands.len()));
    }
    let mut fields = 0;
    for (a, (time, c)) in r.actions.iter().zip(&commands) {
        let at = |e: String| format!("{} at {} ms: {e}", a.command_name, a.time);
        if json!([a.time, a.command_id, a.player_slot_id, a.selected_ids]) != json!([time, c["command_id"], c["player_slot_id"], c["selected_ids"]]) {
            return Err(at(format!("the spec reads command {} at {time} ms", c["command_id"])));
        }
        seen_values(spec, c)?;
        fields += compare(&json!(a.details), c, a.command_id).map_err(at)?;
        if a.command_name == "unknown" {
            return Err(at(format!("unknown command {}", a.command_id)));
        }
        let (from, to) = (c["at"][0].as_u64().unwrap() as usize, c["at"][1].as_u64().unwrap() as usize);
        let mut examples = examples.lock().unwrap();
        let bytes = hex(&data[from..to]);
        // The shortest command that selects something makes the most readable example.
        let cost = |v: &Value| v["bytes"].as_str().unwrap().len() + 1000 * v["decoded"]["selected_ids"].as_array().unwrap().is_empty() as usize;
        let mut c = c.clone();
        c.remove("at");
        let example = json!({"build": build, "bytes": bytes, "decoded": c});
        if examples.get(&(a.command_id, build)).map_or(true, |old| cost(&example) < cost(old)) {
            examples.insert((a.command_id, build), example);
        }
    }
    Ok((r.build_number, commands.len(), fields))
}

#[test]
#[ignore = "needs replays, see the top of the file"]
fn spec_and_parser_agree_on_every_replay() {
    let dir = std::env::var("AOE3_REPLAY_DIR").expect("set AOE3_REPLAY_DIR to a folder of replays");
    let mut files = Vec::new();
    collect(Path::new(&dir), &mut files);
    assert!(!files.is_empty(), "no .age3Yrec files in {dir}");

    let spec = spec();
    let (next, results, examples) = (AtomicUsize::new(0), Mutex::new(Vec::new()), Mutex::new(BTreeMap::new()));
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                let result = check(&spec, path, &examples).map_err(|e| format!("{}: {e}", path.display()));
                results.lock().unwrap().push(result);
            });
        }
    });

    let mut builds: BTreeMap<String, [usize; 3]> = BTreeMap::new();
    let mut problems = Vec::new();
    for result in results.into_inner().unwrap() {
        match result {
            Ok((build, commands, fields)) => {
                let total = builds.entry(build).or_default();
                for (sum, n) in total.iter_mut().zip([1, commands, fields]) { *sum += n; }
            }
            Err(e) => problems.push(e),
        }
    }
    for (build, [replays, commands, fields]) in &builds {
        println!("build {build}: {replays} replays, {commands} commands, {fields} fields agree");
    }
    if let Ok(path) = std::env::var("AOE3_WRITE_EXAMPLES") {
        let list: Vec<Value> = examples.into_inner().unwrap().into_iter().map(|((id, _), v)| json!([id, v])).collect();
        std::fs::write(path, json!(list).to_string()).unwrap();
    }
    assert!(problems.is_empty(), "{} of {} replays:\n{}", problems.len(), files.len(), problems.join("\n"));
}
