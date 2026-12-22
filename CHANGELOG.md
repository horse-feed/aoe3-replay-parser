# Changelog

## Unreleased, spec 1.0.1

Checked with five more builds: 208935, 214822, 226593, 254934 and 357687.

Replays from before August 2022 are read completely: 30 builds from 132601 to 207050, with decks, starting map, treasures and
techs. `rec_format_version` is 4 there. The spec lists what changed between them (section 1.2). In these builds `modifier_id`, `shipment_type` and
`extra_flag` can be missing. Abilities up to build 174943 and native civs up to 207050 have no name, because their numbers meant something else.
Field `federal_card` of `train` is a u8 in the spec, not a u16; the byte after it is `unknown_15`.

One click of `lombard_deposit` was 300 in build 208935; it is 250 from 305820 on.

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

## 0.1.0 (2026-12-22), spec 1.0.0

First public version. Checked with game builds 234693, 270052, 305820, 386756, 608482 and 608630.
