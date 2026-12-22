//! Makes src/old_game_files.json.z, the home cities and technologies used for replays that contain
//! no game files, from the oldest replay that does:
//!
//!     cargo run --release --example old_game_files -- replay.age3Yrec

use aoe3_parser::game_files::GameFiles;
use std::io::Write;

fn main() {
    let path = std::env::args().nth(1).expect("a replay is needed");
    let mut files = aoe3_parser::parse_replay(path).expect("the replay can be read").files;
    assert!(files.complete());
    files.forget_moved_lists();
    // Removed before this build. The arrival messages of 6 games from 151394 to 194071 fit only this place
    // for the Spanish cards; the other one fits here in one game of 170418.
    files.restore_card("HCFencingSchool", "HCRoyalDecreeSpanish");
    files.restore_card("HCRidingSchool", "HCRoyalDecreeSpanish");
    files.restore_card("DEHCShipGatlings1", "DEHCMassachusettsVolunteers");
    let mut out = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    // Through a Value, so that the order of the names is always the same.
    write!(out, "{}", serde_json::to_value::<&GameFiles>(&files).unwrap()).unwrap();
    std::fs::write("src/old_game_files.json.z", out.finish().unwrap()).unwrap();
}
