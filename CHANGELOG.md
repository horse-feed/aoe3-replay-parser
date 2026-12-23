# Changelog

## Unreleased, spec 1.1.0

Many more units are proven (`production`): in 91 games that were not used for development, 94% of the units whose appearance is known by other means, against 74% before. About one in 400 units in 0.1.0
was really a shot of a soldier who stood still; those are gone. `source` can now also be `free`, for units that nobody ordered, and `unclear`, for Italian Settlers that were trained or came with a
technology. Code that took everything but `shipment` for trained must check for `trained`.

Buildings have `begun_ms` and `finished_ms`, when construction began and ended (`src/ground.rs`). A missing `finished_ms` does not mean that it was never finished.

Orders to build say what became of them: `build_result` is `placed`, `not_paid`, `blocked`, `limit_reached`, `no_socket` or `not_carried_out` (`src/build_checksum.rs`). `placed` follows from it, and more buildings have a
`building_id`. The build order of the summary has `build_result` too. With `building_id_proof` `only_one`, the id is the only one that is left, which is no proof.

`trade_income` lists what trade routes paid: time, player, route, resource and amount (`src/trade_income.rs`).

## 0.1.0 (2026-12-22), spec 1.0.1

Packages for Python (`python/`) and JavaScript (`js/`), a guide to using the parser (`docs/USING.md`), and `--summary` on the command line: what the demo page shows, as JSON.
`spec/REPLAY_FORMAT.md` now describes the newest build only; what differs in older ones moved to `spec/HISTORY.md`.

Names that depend on the build now come from the game's data files, which the replay contains (`src/game_files.rs`): abilities, powers, unit
commands, native civs, revolutions and the order, age and amount of home city cards. In older builds some shipments had the name of a neighboring card,
or none if the deck held a card that was removed later. `lookup::builds` is gone.

Orders of technologies, ages and shipments have `done_ms`, the time of completion, if a checksum of the replay proves it (`src/tech_checksum.rs`, spec section 4.6). This does not
depend on the language of the game. A missing `done_ms` does not mean that the order failed. Needs a replay that contains the game's data files, build 201020 or later.

A player whose connection ended (command 16 with its last byte 1) was mistaken for the winner, and those who stayed for players who resigned. `resigns` now has `dropped_out`.
Shipments of games that start in a late age are proven by the checksums as well. Tributes say who gets them.

Players have `production`: units that certainly came out of a building, with time, number, whether they were trained or shipped, and the building if its id is known
(`src/unit_checksum.rs`, spec section 4.6). About one in four ordered units is proven this way. A unit that is not listed may well have been made. Orders are not marked.

Fixed: the deck used was not found if a ready-made deck had the same id, or in resumed games; the cards of an Italian Basilica were
taken for a deck of the next player; AI players were not marked in single-player games (`is_ai`); the two extra cards of the
United States in the Industrial Age were missing. `age_ups` has the ages reached, taken from the technology itself. `map_file` is the
map that was played, where `map_name` can be the name of a list. A file that is cut off gets a warning.
The decks of AI players are complete, so their shipments have names. `is_treaty` was true in games without a treaty; `treaty_minutes` is new.
The starting objects of some resumed games could not be read. The web version crashed on a file whose bytes looked like a team with billions of members.
`called_units` lists what came out of a levy, a Community Plaza and the like. `wall_to_gate_transform` also turns other buildings into another type.

Checked with five more builds: 208935, 214822, 226593, 254934 and 357687.

Replays from before August 2022 are read completely: 31 builds from 132601 to 207050, with decks, starting map, treasures and
techs. `rec_format_version` is 4 there. The spec lists what changed between them (section 1.2). In these builds `modifier_id`, `shipment_type` and
`extra_flag` can be missing. Replays up to 199293 contain no game files; their card names follow build 201696, and their abilities and native civs have no name.
Field `federal_card` of `train` is a u8 in the spec, not a u16; the byte after it is `unknown_15`.

One click of `lombard_deposit` was 300 in build 208935; it is 250 from 305820 on.

The build order now also lists Trading Posts ordered with `build_tp_socket` and livestock sold. A player's summary has
`livestock_sales` and `other_orders` (ransoms, trade route resources, tributes, Lombard deposits, Trade Monopoly). A test fails
if a command reaches neither and is not left out on purpose.

The value in `sell_livestock` is the resource the animal is sold for (`resource_type`, was `unknown_0`).

Command 67 is `move_all_military` (was `unknown_67`), confirmed in a test game on build 608630.

Four more commands, each from a test game on build 608630: 64 is `trade_monopoly`, 73 `toggle_garrison_mode` (Hacienda),
78 `pay_foundation` (Italian Architects) and 80 `lombard_deposit`.

`ai_chat` is also a player's request to an allied AI, with one field more. Such frames were cut short before.
Fields `unknown_0`, `unknown_4`, `unknown_8` and `unknown_28` of the spec are now `kind`, `request_id`, `argument_type` and `value_count`.

The `flag` of `tribute` marks the first resource of one send. All 64 cheats have names; 13 was not typed.

Resource 0 in `tribute` is coin, not food. Market trades were not affected.

The description says that chat messages with time 0 can come from the match before.

Age-ups of the United States, Mexicans, native civilizations and African civilizations were missing from the analysis.
Entries of `age_ups` also have a `tech_name`.

The demo page is now an analysis tool with tabs for the overview, build orders (with the
decks and icons, drawn with the game's art), a map with playback, and an event log with CSV export. The map shows the game's ground,
resources, treasures and buildings.
Collected treasures are read from the checksums of the frames (new spec section 4.6): `collected_ms`, `collected_by` and `contested` of
each treasure. The demo page shows them in the build orders, the event log and on the map.

Orders to build have `placed`, from the checksums too: whether the foundation was placed.

The new module `fights` finds lost units and fights; the demo page shows them. Command 37 `control_group` was described wrongly:
type 0 removes units from a group, and the game sends it when a unit dies. `action` is now `add` or `remove`.

Ages reached, completed research and arrived shipments are recognized in all 15 languages of the game.

After a revolution, shipments get the names of the cards from the revolution's own deck. They had the names of the old deck.

## First public state, spec 1.0.0

First public version. Checked with game builds 234693, 270052, 305820, 386756, 608482 and 608630.
