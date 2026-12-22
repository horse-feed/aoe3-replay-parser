//! The spec and the parser must describe the same format. These tests need no replays.

mod common;

use aoe3_parser::command::parse_command;
use aoe3_parser::lookup::{command_name, VERIFIED_BUILDS};
use common::{command, record, spec, unhex, Reader};
use serde_json::Map;

#[test]
fn examples_decode_as_written() {
    let spec = spec();
    let mut tested = 0;
    for c in spec["commands"].as_array().unwrap() {
        let Some(examples) = c.get("examples") else {
            assert_eq!(c["status"], "unseen", "{} needs an example", c["name"]);
            continue;
        };
        for example in examples.as_array().unwrap() {
            let bytes = unhex(example["bytes"].as_str().unwrap());
            let build = example["build"].as_u64().unwrap();

            let mut r = Reader { data: &bytes, pos: 0 };
            let read = command(&spec, &mut r, build).unwrap();
            assert_eq!(r.pos, bytes.len(), "{}: the spec leaves bytes over", c["name"]);
            for (key, value) in example["decoded"].as_object().unwrap() {
                assert_eq!(&read[key], value, "{}: {key}", c["name"]);
            }

            let (action, used) = parse_command(&bytes, build as u32).unwrap();
            assert_eq!(used, bytes.len(), "{}: the parser leaves bytes over", c["name"]);
            assert_eq!(action.command_id as u64, c["id"].as_u64().unwrap());
        }
        tested += 1;
    }
    assert!(tested >= 30, "only {tested} examples");
}

#[test]
fn names_agree_everywhere() {
    let text = include_str!("../spec/REPLAY_FORMAT.md");
    let headings: Vec<&str> = text.lines().filter(|l| l.starts_with("### Cmd ")).collect();
    let spec = spec();
    let commands = spec["commands"].as_array().unwrap();
    for c in commands {
        let (id, name, status) = (c["id"].as_u64().unwrap(), c["name"].as_str().unwrap(), c["status"].as_str().unwrap());
        if status != "unseen" {
            assert_eq!(command_name(id as u32), name);
        }
        let heading = format!("### Cmd {id} — `{name}` — {}", status.to_uppercase());
        assert!(headings.contains(&heading.as_str()), "REPLAY_FORMAT.md has no heading '{heading}'");
    }
    assert_eq!(headings.len(), commands.len());
}

#[test]
fn builds_are_labelled() {
    let spec = spec();
    let builds: Vec<u32> = spec["builds"]["verified"].as_array().unwrap().iter().map(|b| b["build"].as_u64().unwrap() as u32).collect();
    assert_eq!(builds, VERIFIED_BUILDS);
    let readme = include_str!("../README.md");
    let text = include_str!("../spec/REPLAY_FORMAT.md");
    for b in spec["builds"]["verified"].as_array().unwrap() {
        assert!(text.contains(&format!("| {} |", b["build"])), "REPLAY_FORMAT.md does not list build {}", b["build"]);
        assert!(readme.contains(&format!("| {} |", b["build"])), "README.md does not list build {}", b["build"]);
    }
    assert!(text.contains(&format!("Spec version {}", spec["spec_version"].as_str().unwrap())));
}

#[test]
fn stance_payload_depends_on_the_build() {
    let spec = spec();
    let layout = &spec["commands"].as_array().unwrap().iter().find(|c| c["id"] == 53).unwrap()["payload"];
    for (build, size) in [(386756, 8), (608482, 12)] {
        let mut r = Reader { data: &[0; 20], pos: 0 };
        record(&spec, layout, &mut r, build, Map::new()).unwrap();
        assert_eq!(r.pos, size);
    }
}

/// Every payload field has a row in the readable spec, under its command.
#[test]
fn readable_spec_has_every_field() {
    let text = include_str!("../spec/REPLAY_FORMAT.md");
    for c in spec()["commands"].as_array().unwrap() {
        let start = text.find(&format!("### Cmd {} ", c["id"])).unwrap();
        let section = &text[start..start + text[start + 4..].find("\n##").map_or(text.len() - start, |n| n + 4)];
        for f in c["payload"].as_array().unwrap() {
            let row = format!("| {}", f["type"].as_str().unwrap());
            let name = format!("| `{}` |", f["name"].as_str().unwrap());
            assert!(section.lines().any(|l| l.contains(&row) && l.contains(&name)), "command {}: no row for {name}", c["id"]);
        }
    }
}
