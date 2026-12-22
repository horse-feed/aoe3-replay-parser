# AoE3:DE replay parser

Reads replays (`.age3Yrec`) of Age of Empires III: Definitive Edition: players, orders, build orders, shipments, age-ups, chat, the starting map
and, when a side resigned, the winner. It comes in three parts:

- **Parser**, a Rust library and command line program: [`src/`](src)
- **Description of the file format**, [for reading](spec/REPLAY_FORMAT.md) and [for programs and agents](spec/replay_format.json)
- **[Demo page](https://horse-feed.github.io/aoe3-replay-parser/)** that shows a replay in the browser without uploading it: [`web/`](web)

## Game versions

The game is patched often and the format changes with it. One parser reads all of these builds:

| Game build | Recorded | Replays checked |
|---|---|---|
| 132601 | 2020 to 2022 | 1 |
| 132912 | 2020 to 2022 | 1 |
| 134624 | 2020 to 2022 | 1 |
| 135159 | 2020 to 2022 | 1 |
| 136097 | 2020 to 2022 | 1 |
| 145897 | 2020 to 2021-02 | 1 |
| 149565 | 2020 to 2022 | 1 |
| 151394 | 2020 to 2022 | 1 |
| 152776 | 2020 to 2022 | 1 |
| 154583 | 2020 to 2022 | 1 |
| 155704 | 2020 to 2022 | 1 |
| 158402 | 2020 to 2022 | 1 |
| 158884 | 2020 to 2022 | 1 |
| 160787 | 2020 to 2022 | 1 |
| 161253 | 2020 to 2022 | 2 |
| 169326 | 2020 to 2022 | 1 |
| 170418 | 2020 to 2022 | 3 |
| 174943 | 2020 to 2022 | 1 |
| 178653 | 2020 to 2022 | 2 |
| 181902 | 2020 to 2022 | 1 |
| 185617 | 2020 to 2022 | 1 |
| 187932 | 2020 to 2022 | 1 |
| 192285 | 2020 to 2022 | 1 |
| 194071 | 2020 to 2022 | 1 |
| 194799 | 2020 to 2022 | 1 |
| 197298 | 2020 to 2022 | 1 |
| 199293 | 2020 to 2022 | 1 |
| 201020 | 2020 to 2022 | 1 |
| 201696 | 2020 to 2022 | 1 |
| 205665 | 2020 to 2022 | 1 |
| 207050 | 2020 to 2022 | 1 |
| 208935 | 2022-08 | 1 |
| 214822 | 2022-08 to 2022-09 | 2 |
| 224493 | 2022-10 | 1 |
| 226593 | 2022-10 to 2023-01 | 4 |
| 234693 | 2023-01 to 2023-02 | 4 |
| 254934 | 2023-02 to 2023-06 | 1 |
| 270052 | 2023-06 | 10 |
| 305820 | 2023-10 | 8 |
| 357687 | 2023-11 to 2024-01 | 3 |
| 386756 | 2024-02 to 2026-04 | 197 |
| 608133 | 2026-09 | 5 |
| 608482 | 2026-10 to 2026-11 | 4 |
| 608630 | 2026-11 to 2026-12 | 11 |

For any other build the parser does its best and says so in `warnings`. What changed in which build is in
[section 1 of the format description](spec/REPLAY_FORMAT.md#1-versions). [CONTRIBUTING.md](CONTRIBUTING.md) explains how to add a build.

## Use

```
cargo run --release -- game.age3Yrec          # overview
cargo run --release -- game.age3Yrec --bo     # build orders
cargo run --release -- game.age3Yrec --json   # everything
cargo run --release -- game.age3Yrec --map    # starting map
```

```rust
let replay = aoe3_parser::parse_replay("game.age3Yrec")?;
for player in &replay.players {
    let summary = aoe3_parser::analysis::player_summary(&replay.actions, player.slot_id, replay.duration_seconds);
    println!("{} ({}): {:?}", player.name, player.civ_name, summary.trained);
}
```

Use `default-features = false` for the library without the command line parts.

**A replay mostly stores orders, not results.** A trained unit in the output is one that was ordered. Resources and scores cannot be read. Some results can be:
placed buildings, collected treasures, ages reached, finished research, some shipments and many of the lost units.

## Demo page

```
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown -p aoe3_wasm
cp target/wasm32-unknown-unknown/release/aoe3_wasm.wasm web/aoe3_parser.wasm
python -m http.server --directory web
```

Then open http://localhost:8000.

## Tests

`cargo test --workspace` checks that the parser and both forms of the description agree. To check all your own replays:

```
AOE3_REPLAY_DIR="path/to/Savegame" cargo test --release --test corpus -- --ignored --nocapture
```

## License

[MIT](LICENSE). This project is unofficial and not affiliated with or endorsed by Microsoft. Age of Empires and the names of its units, technologies and
cards, and the pictures in `web/cards`, `web/icons`, `web/gui` and `web/ground`, belong to Microsoft and are not covered by the license.
The sample replay of the demo page is a public tournament recording.
