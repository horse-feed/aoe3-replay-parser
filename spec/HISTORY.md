# Older versions of the replay format

[REPLAY_FORMAT.md](REPLAY_FORMAT.md) describes the current version of the game. This document lists how older builds differ from it, and what was checked in which build.
[replay_format.json](replay_format.json) has the same conditions for programs.

Contents: [Changes](#changes) · [Ids that change meaning](#ids-that-change-meaning) · [Notes on single commands](#notes-on-single-commands) · [Technology listing](#technology-listing) ·
[Builds checked](#builds-checked) · [Builds of each command](#builds-of-each-command)

## Changes

| First seen | Last build without it | Command | Change |
|---|---|---|---|
| 149565 | 136097 | 12 `ability` | A u8 was added at the end if `order_type` is 0: 36 to 37 bytes |
| 154583 | 152776 | 2 `train` | `federal_card` was added at the end if `order_type` is 0 or 2: 14 to 15 bytes |
| 154583 | 151394 | 63 `triggered_spawn` | `modifier_id` was added: 12 to 16 bytes |
| 155704 | 151394 | 23 `wall_to_gate_transform` | `extra_flag` was added: 5 to 6 bytes |
| 169326 | 161253 | 61 `set_shipment_point` | `shipment_type` was added: 4 to 8 bytes |
| 178653 | 174943 | 0 `move` | Two i32 -1 were added at the end: 24 to 32 bytes |
| 205665 | 201696 | 2 `train` | A second u8 was added at the end if `order_type` is 0 or 2: 15 to 16 bytes |
| 208935 | 207050 | Chat messages | A u8 was added at the end, together with `rec_format_version` 5 |
| 608482 | 386756 | 2 `train` | A u32 0xFFFFFFFF was added at the end of the payload |
| 608482 | 386756 | 53 `set_stance` | The payload grew from 8 to 12 bytes, with the unit type at offset 4. The old payload is u32 `stance_id` and u32 `unknown_4`, uninitialized memory |

For a build in the gap, look at the bytes: every command starts with 01, so FF FF FF FF after a `train` belongs to it. For
`set_stance`, take 12 bytes only if a plausible command starts at +12 and not at +8.
The same works for the older changes: take the size after which another command starts or the frame ends.
A build is "without" a change only if its replays contain the command: 152776 has no `triggered_spawn` and 152776 to 160787 no
`wall_to_gate_transform`.

Setup and world state:

| First seen | Last build without it | Place | Change |
|---|---|---|---|
| 149565 | 136097 | `P6`, section 3.7 | The list at offset 76 has 6 numbers instead of 5 |
| 154583 | 152776 | Decks, section 3.3 | Version 5 instead of 4, with one more u8 |
| 154583 | 152776 | Tech status, section 3.7 | An entry ends with 34 bytes instead of 33 |
| 169326 | 161253 | Resource lists, section 3.7 | A ninth resource, influence. Before that, the count is 8 in `P6` and in the tech status |
| 192285 | 187932 | `P6`, section 3.7 | The list at offset 76 has 7 numbers instead of 6 |
| 201020 | 199293 | Game data files, section 3.6 | The replay contains them |
| 208935 | 207050 | Header, section 3.1 | `rec_format_version` is 5 instead of 4 |

The parser also accepts `rec_format_version` 3, where the version text is at 0x10B. No such replay was available for a test.

## Ids that change meaning

Units, techs, abilities, powers, AI prompts and native civs are stored as positions in game data files. Patches insert
entries in the middle of those files, so **the same number can mean something else in another build**, with no change in layout.

| Id | Position in | Between 386756 and 608630 |
|---|---|---|
| `proto_id`, `tech_id` | `protoy.xml`, `techtreey.xml` | Moved. Use the tables stored in the replay, section 3.5 of the format |
| `command_index` (12) | `abilities/abilities.xml` | Moved |
| `power_id` (12) | `abilities/powers.xml` | Moved |
| `prompt_id` (41) | `chatsets.xml` | Depends on the build |
| `card_index` (2) | home city files, sorted | Card order changed for 13 of 22 civs |
| civ | `civs.xml` | 46 and 47 are new, every native moved up |
| `mode_id` (25) | `protounitcommands.xml` | Only additions at the end |
| `stance_id` (53) | `battle.xml` | Only additions at the end |

A `proto_id` is the position of the `<unit>` in the file, **not** its `id` attribute. The two agree up to 1462 and then diverge.

Civs 1 to 45 are the same in all builds tested. 46 and 47 were native civs before build 608630. Stance 37 exists only in build 608630.

## Notes on single commands

- **2 `train`**: replays up to 199293 do not contain the home city files. With those of 201696, and three cards that were removed before it, 723 of 759 names in 76 games match the
  arrival message. Of the 36 others, 15 are from one Ottoman deck of 192285.
- **12 `ability`**: `command_index` was checked against ability messages in chat for 386756 and 608630. In 178653 to 357687, indices up to 133 agree with
  386756 and later ones drift. Up to 174943 the list is another one: 91 belongs to the Explorer up to 158884. The file in the replay has the right names, from 201020 on.
- **23 `wall_to_gate_transform`**: 482 is `CWallGate` in both 386756 and 608630.
- **25 `change_mode`**: before 608630, AI players were only seen with prefix 0x01FF and -1.
- **44 `cheat`**: the phrases were typed in 608630. Replays of 386756 contain only 33 and 9.
- **80 `lombard_deposit`**: one click deposited 300 in a game from August 2022 (build 208935), 250 since.

## Technology listing

Number of values after the id of a technology in checksum 7 (section 4.6 of the format):

| Builds | Values |
|---|---|
| 201020 to 201696 | 98 |
| 205665 to 208935 | 114 |
| 214822 to 254934 | 115 |
| 270052 to 386756 | 116 |
| 608133 to 608630 | 120 |

## Builds checked

| Build | Replays | Recorded | What was checked |
|---|---|---|---|
| 132601 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 132912 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 134624 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 135159 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 136097 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 145897 | 1 | 2020 to 2021-02 | Layout; names from the tables in the replay |
| 149565 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 151394 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 152776 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 154583 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 155704 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 158402 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 158884 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 160787 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 161253 | 2 | 2020 to 2022 | Layout; names from the tables in the replay |
| 169326 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 170418 | 3 | 2020 to 2022 | Layout; names from the tables in the replay |
| 174943 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 178653 | 2 | 2020 to 2022 | Layout; names from the tables in the replay |
| 181902 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 185617 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 187932 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 192285 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 194071 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 194799 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 197298 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 199293 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 201020 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 201696 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 205665 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 207050 | 1 | 2020 to 2022 | Layout; names from the tables in the replay |
| 208935 | 1 | 2022-08 | Layout; names from the tables in the replay |
| 214822 | 2 | 2022-08 to 2022-09 | Layout; names from the tables in the replay |
| 224493 | 1 | 2022-10 | Layout; names from the tables in the replay |
| 226593 | 4 | 2022-10 to 2023-01 | Layout; names from the tables in the replay |
| 234693 | 4 | 2023-01 to 2023-02 | Layout; names from the tables in the replay |
| 254934 | 1 | 2023-02 to 2023-06 | Layout; names from the tables in the replay |
| 270052 | 10 | 2023-06 | Layout; names from the tables in the replay |
| 305820 | 8 | 2023-10 | Layout; names from the tables in the replay |
| 357687 | 3 | 2023-11 to 2024-01 | Layout; names from the tables in the replay |
| 386756 | 197 | 2024-02 to 2026-04 | Layout and meaning, plus about 60 controlled test games |
| 608133 | 5 | 2026-09 | Layout. One full game; four ended at once |
| 608482 | 4 | 2026-10 to 2026-11 | Layout; names from the files in the replay |
| 608630 | 11 | 2026-11 to 2026-12 | Layout and meaning, controlled test games |

"2020 to 2022" is between the release of the game in October 2020 and build 208935; the replays do not say when they were recorded.
For 254934 the date is between those of the builds next to it. For 208935, 214822, 226593 and 357687 the dates are those of the upload to a replay site.

"Layout" means that every byte of the command stream was decoded from the JSON file alone, with no gaps, and that every
command agreed with the parser. What the format description says holds for all builds in this table, except for the changes above.

No replay from before 132601 has been seen, nor from the builds between those listed.

No replay from builds 386757 to 608132 has been seen; 386756 was still in use on 2026-04-21. A change listed for 608482 may have come in anywhere in that gap.

## Builds of each command

The last column counts the builds with at least one, out of 41. In the others it may only not have been used. The JSON file lists every build.

| Command | First seen | Last seen | Builds |
|---|---|---|---|
| 0 `move` | 132601 | 608630 | 40 |
| 1 `research` | 132601 | 608630 | 40 |
| 2 `train` | 132601 | 608630 | 40 |
| 3 `train_build` | 132601 | 608630 | 40 |
| 4 `set_gather_point` | 132601 | 608630 | 40 |
| 7 `delete` | 132912 | 608630 | 29 |
| 9 `stop` | 134624 | 608630 | 12 |
| 12 `ability` | 132601 | 608630 | 40 |
| 13 `market_trade` | 132912 | 608630 | 38 |
| 14 `cancel` | 132601 | 608630 | 40 |
| 16 `resign` | 132601 | 608630 | 40 |
| 18 `garrison` | 169326 | 608630 | 5 |
| 19 `tribute` | 386756 | 608630 | 2 |
| 23 `wall_to_gate_transform` | 151394 | 608630 | 18 |
| 25 `change_mode` | 135159 | 608630 | 29 |
| 34 `town_bell` | 154583 | 608630 | 7 |
| 35 `auto_scout` | 194071 | 608630 | 3 |
| 37 `control_group` | 132601 | 608630 | 40 |
| 41 `ai_chat` | 386756 | 608630 | 2 |
| 44 `cheat` | 386756 | 608630 | 2 |
| 46 `production_queue` | 132601 | 608630 | 40 |
| 48 `ransom_confirm` | 154583 | 608630 | 18 |
| 53 `set_stance` | 132601 | 608630 | 37 |
| 57 `set_trade_route_resource` | 132912 | 608630 | 18 |
| 58 `auto_repair` | 149565 | 608630 | 20 |
| 61 `set_shipment_point` | 132601 | 608630 | 34 |
| 62 `trigger_ability` | 132601 | 608630 | 34 |
| 63 `triggered_spawn` | 132601 | 386756 | 32 |
| 64 `trade_monopoly` | 608630 | 608630 | 1 |
| 66 `deck_select` | 132601 | 608630 | 40 |
| 67 `move_all_military` | 154583 | 608630 | 11 |
| 71 `sell_livestock` | 169326 | 386756 | 8 |
| 72 `chaos_ability_tokens` | 169326 | 386756 | 8 |
| 73 `toggle_garrison_mode` | 270052 | 608630 | 2 |
| 78 `pay_foundation` | 208935 | 608630 | 5 |
| 79 `build_tp_socket` | 226593 | 386756 | 7 |
| 80 `lombard_deposit` | 208935 | 608630 | 5 |
