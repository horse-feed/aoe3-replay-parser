# Working on the parser

## Rules for game versions

1. **One parser for all builds.** Replays never change after they are recorded, so support for a build is never removed. The build
   number is at the start of every replay.
2. **Say which build.** Anything that differs between builds names the build in the code, in `spec/replay_format.json` and in
   `spec/HISTORY.md`. `spec/REPLAY_FORMAT.md` describes only the newest build.
3. **Only claim what was checked.** A build is in `VERIFIED_BUILDS` when its replays pass the test in `tests/corpus.rs`. Other builds get a warning.
4. **First seen is not first.** Write "first seen in 608482, last build without it 386756", not "since 608482", unless the builds in between were checked.
5. **Prefer the bytes to the build number** when the change can be told from the data, because the exact build of a change is
   rarely known. Use the build number when it cannot.

## Adding a game build

1. Put some replays of it in a folder. Short games in which you know what you did are the most useful.
2. Decode them:
   `AOE3_REPLAY_DIR=folder cargo test --release --test corpus -- --ignored --nocapture`.
   - *The spec stops before the end*, or *frames could not be read*: the size of a payload changed. The last command before the bad place is
     the suspect. Compare its bytes with the `examples` in `spec/replay_format.json`.
   - *Not in the spec's list of seen values*: a field that never varied now does.
   - *Unknown command*: a new command id.
3. For a changed payload, add fields with an `if` (`build_min`, `build_max` or `next_bytes`) to `spec/replay_format.json`, do the same in `src/command.rs`, and
   describe the new form in `spec/REPLAY_FORMAT.md` and move the old one to `spec/HISTORY.md`.
4. Names of cards, technologies, units, abilities and civs come from the game's data files in the replay, so they need nothing. The English names,
   messages and pictures on the demo page do. This needs the game installed at that build and `pip install lz4 pillow`:

   ```
   python tools/extract_game_data.py "<game folder>/Game/Data/Data.bar" gamedata
   python tools/gen_names.py gamedata
   python tools/gen_cards.py gamedata "<game folder>/Game"
   python tools/gen_map.py gamedata "<game folder>/Game"
   python tools/gen_messages.py gamedata OLDER_GAMEDATA
   ```
5. Compare lists that are not generated with the new files: stances (`battle.xml`), playable civs (`civs.xml`) and AI prompts (`AI/chatsets.xml`).
6. When everything passes, add the build to `VERIFIED_BUILDS`, to `builds` in `spec/replay_format.json`, to the table in
   `spec/HISTORY.md` and, if it is the newest, to section 1 of `spec/REPLAY_FORMAT.md` and the README. A test checks that they match.

## Versions of this project

- The **spec** has its own version, `spec_version`, in both forms. A correction or a new build raises the last or middle number; a change to the structure of
  the JSON file raises the first.
- The **crate** follows semantic versioning for its output.
- [CHANGELOG.md](CHANGELOG.md) lists both, with the builds they cover.

## Privacy

Replays hold player names and chat. Do not add replays or their contents to the repository. The `examples` in the spec are single
commands and hold neither.
