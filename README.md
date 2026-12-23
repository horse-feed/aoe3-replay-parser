# AoE3:DE replay parser

Reads replays (`.age3Yrec`) of Age of Empires III: Definitive Edition: players, orders, build orders, shipments, age-ups, chat, the starting map
and, when a side resigned, the winner. It comes in three parts:

- **Parser**, a Rust library and command line program: [`src/`](src)
- **Description of the file format**, [for reading](spec/REPLAY_FORMAT.md) and [for programs and agents](spec/replay_format.json), with [the changes since older versions](spec/HISTORY.md)
- **[Demo page](https://horse-feed.github.io/aoe3-replay-parser/)** that shows a replay in the browser without uploading it: [`web/`](web)

## Game versions

One parser reads replays from the release of the game in October 2020 up to build 608630 of November 2026, and was checked with 44 builds in between
([list](spec/HISTORY.md#builds-checked)). For any other build it does its best and says so in `warnings`. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to add a build.

## Use

| From | Install | Read a replay |
|---|---|---|
| Python | `pip install https://horse-feed.github.io/aoe3-replay-parser/aoe3_replay-0.1.0-py3-none-any.whl` | `aoe3_replay.parse("game.age3Yrec")` |
| Node.js | `npm install https://horse-feed.github.io/aoe3-replay-parser/aoe3-replay-0.1.0.tgz` | `await parse(await readFile('game.age3Yrec'))` |
| Web page | `import { parse } from 'https://horse-feed.github.io/aoe3-replay-parser/aoe3_replay.js'` | `await parse(file)` |
| Rust | `cargo add aoe3_parser --git https://github.com/horse-feed/aoe3-replay-parser --no-default-features` | `aoe3_parser::parse_replay("game.age3Yrec")?` |
| Command line, any other language | Download for [Windows](https://github.com/horse-feed/aoe3-replay-parser/releases/latest/download/aoe3_parser-windows.exe) or [Linux](https://github.com/horse-feed/aoe3-replay-parser/releases/latest/download/aoe3_parser-linux) | `aoe3_parser game.age3Yrec --summary` prints JSON |

**[The guide](docs/USING.md)** has complete examples, also for C# and Go, and describes the result.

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
