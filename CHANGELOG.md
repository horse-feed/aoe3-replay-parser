# Changelog

## Unreleased, spec 1.0.1

Checked with four more builds: 208935, 214822, 226593 and 357687. Builds before 208935 do not decode completely yet.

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

## 0.1.0 (2026-12-22), spec 1.0.0

First public version. Checked with game builds 234693, 270052, 305820, 386756, 608482 and 608630.
