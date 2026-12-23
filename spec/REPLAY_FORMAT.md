# Age of Empires III: Definitive Edition replay format

Spec version 1.0.1. This is an unofficial description of `.age3Yrec` files, worked out from replays, the game's data files
and controlled test games. It is not from the game's makers.

**Programs and agents:** use [replay_format.json](replay_format.json), which describes the command stream completely enough to decode it.
This document has the same layout for reading, plus the world state, the evidence and the open questions. The tests
fail if the two disagree.

Contents: [1 Versions](#1-versions) · [2 File container](#2-file-container) · [3 Setup and world state](#3-setup-and-world-state) ·
[4 Command stream](#4-command-stream) · [5 Command prefix](#5-command-prefix) · [6 Commands](#6-commands) · [7 Losses](#7-losses) · [8 Lists](#8-lists) ·
[9 Open questions](#9-open-questions)

## 1. Versions

The game is patched often and the format changes with it. **The build number is what counts**: it is stored in every
replay (section 3.1), for example `AoE3DE_s.exe 608630`.
`rec_format_version` is 4 up to build 207050 and 5 from 208935 on, and says nothing about the other changes below.

### 1.1 What this spec was checked against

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
command agreed with the parser. Statements here without a build hold for all builds in this table.

No replay from before 132601 has been seen, nor from the builds between those listed.

No replay from builds 386757 to 608132 has been seen; 386756 was still in use on 2026-04-21. A change listed for 608482 may have come in anywhere in that gap.

### 1.2 Layout changes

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
| 608482 | 386756 | 53 `set_stance` | The payload grew from 8 to 12 bytes, with the unit type at offset 4 |

For a build in the gap, look at the bytes: every command starts with 01, so FF FF FF FF after a `train` belongs to it. For
`set_stance`, take 12 bytes only if a plausible command starts at +12 and not at +8.
The same works for the older changes: take the size after which another command starts or the frame ends.
A build is "without" a change only if its replays contain the command: 152776 has no `triggered_spawn` and 152776 to 160787 no
`wall_to_gate_transform`.

The setup and world state changed as well:

| First seen | Last build without it | Place | Change |
|---|---|---|---|
| 154583 | 152776 | Decks, 3.3 | Version 5 instead of 4, with one more u8 |
| 154583 | 152776 | Tech status, 3.6 | An entry ends with 34 bytes instead of 33 |
| 169326 | 161253 | Resource lists, 3.6 | A ninth resource, influence |

### 1.3 Ids that change meaning

Units, techs, abilities, powers, AI prompts and native civs are stored as positions in game data files. Patches insert
entries in the middle of those files, so **the same number can mean something else in another build**, with no change in layout.

| Id | Position in | Between 386756 and 608630 |
|---|---|---|
| `proto_id`, `tech_id` | `protoy.xml`, `techtreey.xml` | Moved. Use the tables stored in the replay, section 3.5 |
| `command_index` (12) | `abilities/abilities.xml` | Moved |
| `power_id` (12) | `abilities/powers.xml` | Moved |
| `prompt_id` (41) | `chatsets.xml` | Depends on the build |
| `card_index` (2) | home city files, sorted | Card order changed for 13 of 22 civs |
| civ | `civs.xml` | 46 and 47 are new, every native moved up |
| `mode_id` (25) | `protounitcommands.xml` | Only additions at the end |
| `stance_id` (53) | `battle.xml` | Only additions at the end |

A `proto_id` is the position of the `<unit>` in the file, **not** its `id` attribute. The two agree up to 1462 and then diverge.

### 1.4 A newer build

Expect new payload sizes. The frame layout gives a strict check: each frame must end exactly where the next begins, so
a wrong size shows up as a frame that does not. A wrong size on the last command of a frame can go unnoticed if you
search for the next frame instead of requiring it. [CONTRIBUTING.md](../CONTRIBUTING.md) has the steps.

## 2. File container

| Offset | Type | Description |
|---|---|---|
| 0 | 4 bytes | ASCII `l33t` |
| 4 | u32 | Size of the unpacked data |
| 8 | ... | zlib stream |

All numbers are little-endian. Everything below describes the **unpacked** data. 27 to 93 KB of debug labels for desync checks follow the zlib stream; they
hold no game data.

## 3. Setup and world state

This part is only partly decoded, so the parser searches for markers rather than reading it from start to end.

### 3.1 Header

| Offset | Type | Description |
|---|---|---|
| 0 | u32 | `rec_format_version`, 4 up to build 207050, 5 from 208935 on. The parser also accepts 3, untested |
| 4 | u32 | Game time in ms at which a game resumed from a save starts, else 0 |
| 30 | u8 | Slot of the player whose view was recorded |
| 0x111 | u32 + UTF-16 | Length and text of the version: exe name, then build number. At 0x10B if `rec_format_version` is 3 |

### 3.2 Game settings

Multiplayer replays have a list of settings: u32 name length, ASCII name, u8 type (1 f32, 2 u32, 5 bool, 9 string), value. It holds the map,
rules and all players. **Single-player recordings have no such list**; their players come from the `BP` blocks in section 3.6.

### 3.3 Decks

Marker `00 00 00 44 6B` (`Dk`), u32 size, u32 version. Per deck: u32 id, name (u32 length, UTF-16), u32 game id, u8 is default, in version 5 one
more u8, u32 card count, and that many u32 tech ids. The version is 4 up to build 152776 and 5 from 154583 on.

### 3.4 Teams

Marker `54 45` (`TE`) with a 12 at offset 6. Per team: u32 id, name, and the member slots as u32.

### 3.5 Unit and tech names

Every replay stores the unit and tech names of its own build, in id order: u32 length, then the name, repeated. Find the tables by a known run of names: `Settler`
followed by `Pikeman` for units, `HuntingDogs` for techs, then walk back to the start. This makes `proto_id` and `tech_id` safe across builds.

### 3.6 Game data files

Every replay also contains the data files that the game was played with: `techtree`, `proto`, `civs`, `homecity` (one for each civ), `abilities`, `powers`,
`protounitcommands`, `politicians`, `nuggetmanager`, `battles`, `traderoutes` and about 400 `tactics`. All replays from build 201020 on have them; those up to 199293 do not. They are the surest source for
every id that changes between builds, and for facts such as the age and amount of a card. Even replays of one build can differ: the game's data is patched without a new build number.

Each file is a binary XML document:

| Bytes | Meaning |
|---|---|
| `58 31` | "X1" |
| u32 | Length of the rest |
| `58 52`, u32 4, u32 8 | "XR" and version |
| strings | Element names: u32 count, then u32 length in characters and UTF-16LE text for each |
| strings | Attribute names, in the same form |
| node | The root element |

A node is `58 4e` ("XN"), u32 length, its text (string), u32 element name, u32 line in the original file, u32 count of attributes with (u32 name, string value) for each,
and u32 count of child nodes, which follow. The name of the root element tells which file it is; for a home city, its child `civ` tells whose.

### 3.7 World state

The world state fills the space between the embedded game data files and the command stream. It is made of chunks:
a two-letter tag, a u32 body size, then the body. u32 at file offset 4 is the game time in ms at which a game
**resumed from a save** starts, else 0; such a game has no command 66.

| Chunk | Content |
|-------|---------|
| `RN` | Map name, then `name/<?>/<seed>/...`; strings are u32 length + UTF-16LE |
| `PT`, `TM` | Copies of the proto and tech name tables; the last `TM` is the tech status of every player |
| `TN` | Terrain |
| `PL` | Players |
| `Z1` | Every object on the map |
| `W2` | Treasure catalogue, then the treasures on this map |
| `W3` | Object ids |
| `W7` | Map triggers (not decoded) |
| `W1`, `W4`, `W9` | Team names, and map data that is not decoded |

**`TN`:** u8, then a `T3` chunk: u32, a `TT` chunk with the terrain names (u32, u32 group count, per group its name,
u32 count and that many names), u32 tiles x, u32 tiles z, f32 tile size (2.0), f32. Then chunks that each start with a
u32 count: `TT` u8 group per tile, `TS` u16 name within the group per tile, `WC` 4 bytes per corner, `WI` (u32, u32
count, water names) and `WT` u8 water name per tile, 0xFF for land. Then, without a chunk, u32 corner count and f32
height per corner. Grids run along z first: tile (x, z) is number `x * tiles_z + z`. `Carolinas\blackmap` is the area
outside a round map. 96% of the trees and mines in a test game stand within 0.2 of the ground. The rest of `T3` is not decoded.

**`PL`:** a `BP` chunk per player, slot 0 (nature) first: 4 bytes, then parts `P1` to `P9` with a few bytes between some.

| Part | Content |
|------|---------|
| `P1` | u32 slot, name |
| `P2` | Civ id at offset 4 |
| `P3` | u32 a, u32 age, 8 bytes, (4 more bytes if a is 1: seen only in the game resumed in age 2), u32 population, u32 population cap; then unit type groups, units owned by type, objects seen, map areas (`AR`), control groups (`SelectionArmy-0` to `9`) and, in resumed games, statistics every 5 s (`tS`, u32 time in ms at offset 4). None of these are in the output |
| `P4` | Home city. Runs of `cd` chunks (u32 version, u32 card tech id, ...) list each stored deck; a deck already in play is listed once more. Seen in resumed games and for one player who never chose a deck. Players can store identical decks, so compare the counts |
| `P5` | AI script memory, up to 6 MB (not decoded) |
| `P6` | At offset 76: u32 count and that many u32 (5 up to build 136097, 6 in 149565 to 187932, 7 from 192285 on; not decoded). Then u32 9, then f32 coin, wood, food, fame, skill points, XP, shipments, export, influence, and their sum. Names of fame and skill points are guesses; the fifth is nonzero in many games. Up to build 161253 the count is 8 and influence is missing |
| `P7` | At offset 119: f32 handicap, a multiplier on what the player gathers. `aiSetup.xs` sets 0.3 for the easiest AI and 1.3 for the hardest, the only values seen besides 1.0. The rest is constant or a clock |
| `P8` | Not decoded. Wall and hero names |
| `P9` | f32 total XP at the last shipment, f32 total XP at the next one (current XP lies between them for all 384 players). The rest is not decoded and nearly the same in every game |

**Tech status (`TM` whose body starts with the tech count and u32 16):** 25 bytes, then per player, nature first:
u32 tech count, one slot per tech, u32 building count and per building u8, u32 id, u32 count + u32 tech ids; one byte
separates the players. A slot is a u8, 0 for a tech unchanged from the tech tree, else followed by u32 tech id, u32
version and the entry. Version 9 wraps the entry in a `TN` chunk; versions 8 and 9 start it with u8 and an `EM` chunk.
The rest is the same in all: u32 size of the next part (8, 12 or 16), which starts with u32 flags; u32 9 and nine f32 costs in the order of
`P6` (8 and eight up to build 161253); 34 bytes (33 up to build 152776).
Flag 0x01 is available, 0x02 researched. Of 1,837 first orders of a tech, none was for one already researched. 4,549 of 4,561 costs equal
`techtreey.xml`; the other 12 look like balance patches.

**`Tm` (inside `W2`), trade routes:** u32 2, u32 slots, u32 count, then a `Tr` chunk per route: u32 version (8), five u32,
the kind as a string (`dirt`, `snow`, `water`, ...), u32, a `QT` chunk with the tiles it covers (u32, u32 count, u32 x and
z each), u32 point count, f32 x, y, z per point, 20 bytes, f32 length. The stored length equals that of the line through
the points. Every map with trading post sockets has a route.

**`Z1`:** u32 slot count, then per slot a u8, 0 for an empty slot. A used slot goes on with u32 id, an `H1` chunk, a
u8, and 8 more bytes if that is not 0. The `H1` body starts with an `EN` chunk: u32 id, u32 0, u32 owner slot (0 nature), 16 bytes, f32 x, y, z.
A `UN` chunk follows within a few bytes, and right after it u32 proto id. Ids of 200000 and up have no name.

**Catalogue entry (`Nu`):** u32, a `BN` chunk header, a `BO` chunk header, name (u32 length, ASCII), u32 number, 16 bytes,
u32 reward type, 4 bytes, u32 proto id of its map object, u32 count + u32 map types, u32 resource, f32 amount.
Reward types: 1 resource, 2 spawn unit, 4 speed, 5 hitpoints, 6 convert unit, 7 tech. Resources: 0 coin, 1 wood,
2 food, 5 XP, 6 shipments, 8 influence. All resource amounts agree with `nuggets.xml`.

**Treasures on the map:** u32 count, then per treasure u32 catalogue number and an `Ny` chunk: 8 bytes, u32 object id,
16 bytes, u32 guardian count, and per guardian a `k2` chunk with the object id at offset 4. A resumed game still
lists collected treasures.

2,879 of 2,879 treasures in 190 replays point at an object of the type their catalogue entry names, and objects are where they were clicked in a test game.

## 4. Command stream

### 4.1 Start

The stream begins after the bytes `9A 99 99 3D`. The first frame has no header: its flags byte is 93 bytes after the start of the marker.
The marker bytes can also occur in map data, so take the first one whose flags byte has all of 0x1F set.

### 4.2 Frames

| Type | Field |
|---|---|
| u8 | 1 |
| u32 x 2 | 0, 0 |
| u32 | 25, the number of checksums |
| u32 x 25 | Desync checksums, section 4.6 |
| u8 | Flags, section 4.3 |
| f32 ... | Camera, as the flags say |
| u32 + entries | Chat messages |
| u8 | Milliseconds since the last frame |
| ... | Commands, if flagged |
| u8 + u32 each | Selected entities, if flagged |
| u8 + u8 each | Slots of players leaving the game |

The data ends inside the last frame: before the list of leaving players, or now and then right after a frame header.

Game time is the sum of the milliseconds. This parser does not count the first frame (35 ms in single player, 100 ms in multiplayer), so its times are that much lower
than the full sum.

### 4.3 Frame flags

| Bit | Adds |
|---|---|
| 0x01 | Nothing; always set |
| 0x02, 0x04, 0x08 | f32 camera x, y (height), z, sent when changed |
| 0x10 | f32 x 9: camera forward, up and right unit vectors |
| 0x20 | Commands with a u8 count |
| 0x40 | Commands with a u32 count |
| 0x80 | Selection |

Camera and selection are those of the **recording player** only.

### 4.4 Chat messages

Per message: u32 sender, u32 slot of the player who sees it, u32 length, UTF-16 text, u8. The game's own messages, such as shipment arrivals and age-ups,
are here too, with sender 0, in the language of the recording player.

A **map flare** is a message as well: its text is x, y, z and a fourth number that was always 0, as in `245.535873 -2.227120 194.351563 0`.

"... improvement complete." and "... Shipment has arrived." go to the player who owns the research or shipment (all 379 shipment
messages and all but 1 of 1,431 research messages that match an order), so they confirm orders of every player. Shipments of units and
resources are mostly not announced.

Messages are in the language of the recorder's game. The game's `strings/<language>/stringtabley.xml` has the texts: symbols
`cStringPlayersColonyReachedAge2` to `...Age5` for ages reached, `cStringGenericTechMessage` for research.

Messages with time 0 can be left over from the match the recorder played before: they may name players who are not in this one.
Skip them when looking for events such as age-ups.

### 4.5 Orders are not results

A command records that an order was given, not that it worked. Of 2,789 research orders by people, 767 repeat an earlier one. Shipments, age-ups and finished improvements can be confirmed from
the checksums (section 4.6) or chat; trained units cannot.

### 4.6 Checksums

The 25 checksums of a frame are there to notice that two computers disagree about the game, so they cover what **happened**.
Each is a CRC32 (polynomial 0xEDB88320, start 0, no final xor) over u32 values, little-endian, that the game computed in that frame; 0 if there were none.
The table after the compressed data names the values, for example `setResource -- resourceID`. A name without a value adds the constant 0x140275E3.

| Checksum | Values |
|---|---|
| 1 | Resource gains: u32 resource (0 coin, 1 wood, 2 food), f32 new amount, u32 0, f32 old amount |
| 6 | World: length and time of the frame, a random number, then objects that were made, see below |
| 7 | Technologies: a listing for every player, and the effects of what was completed, see below |
| 16 | Objects created, removed and so on: 0x140275E3, u32 object id |

A checksum cannot be turned back into many values, but a guess can be tested. **Collected treasures**: when checksum 16 is the CRC of
0x140275E3 and the id of a treasure (section 3), that treasure was collected; the reward is added in the frame before. In 459 games of all builds, 3,906 treasures were found this
way. All of them had been clicked before, and none was clicked again. In 234 of 236 pickups of the first minute that could be read, checksum 1 has exactly the amount of the
treasure catalogue. Collecting takes 3.36 s, so the player is the one who last sent a unit there at least that long before: 170 of 171 match the game's message. The game names the player in a
message for all rewards but resources (171 of 173), so that is better where it exists.
A treasure that is a captive unit is not removed, so it does not show up; the game's message tells.

**Placed buildings**: an order takes effect in the next frame. After an order to build (command 3), checksum 16 of that frame is not 0 if the building was placed:
4,400 of 4,407 orders in 125 games, against 9% of other frames.

**Units made**: checksum 6 can prove that units came out of a building (`src/unit_checksum.rs`). Its values, all as 4 bytes:

| Value | |
|---|---|
| u32 | Milliseconds since the last frame |
| u32 | A random number below 32768 |
| u32 | Time of the last frame, counted with the first frame (35 ms in single player, 100 ms in multiplayer) |
| u32 unit type, f32 x, f32 y, f32 z, u32 1 | For each object made, in order. Other events add values that are not decoded |

In about nine of ten frames nothing was made. Only the random number is unknown then, so it can be read, and with it the state of the generator: `s = (s * 214013 + 2531011) mod 2^31`,
the number is `s >> 16`. Followed from frame to frame, this leaves few possible random numbers for the frames between.

A unit appears exactly where its building stands, before it walks out. Place and height of a building must be exact, all 32 bits. Those of the start are in
section 3.7 and x and z of others in the order (command 3; for command 79, those of the socket). The height is not recorded. It is near the mean of the terrain corners under
the building, exactly the mean if the ground there is level, and a multiple of 0.5, mostly -1, for a dock. The checksum can be solved for it: the right height is
the one that explains several frames. Units come in batches of 1 to 5, or 10.

A **shipment** adds the units of its card (effects `FreeHomeCityUnit...` of `techtree`) in the same way at the Town Center or another building, usually 40.0 s after the
order. Villagers of a shipment look like trained ones, and a batch of 5 trained cavalry like a card with 5, so shipments must be tested first, and one whose arrival checksum 7
does not prove counts only at 40.0 s if the same units were also being trained there.

Test: in frames with new objects, checksum 16 has their ids, and later orders show who owns these ids. In 136 games of builds 201696 to 386756, 7,827 of 9,826 frames could
be compared this way, and the owner was the same in all of them. With the checksums changed at random, three runs gave 0, 4 and 5 false frames.

Limits: a missing match means **nothing**. About a quarter of the units ordered are found; the rest came out in a frame with other events, or of a building whose height was not found. When two players
built in the same place, such as a Trading Post that was lost and rebuilt, nothing tells whose units they are, so none are listed. Units from abilities, treasures and the like are not covered.

**Completed technologies, ages and shipments**: checksum 7 covers the technologies of all players, so a completion can be proven and timed to the frame
(`src/tech_checksum.rs`). All of the following comes from comparing computed values; what a flag means is known from its name only.

Every frame ends with a **listing**: for each player, nature first, u32 slot and u32 number of technologies, then an entry for each technology that changed in the frame
before, by id. In most frames nothing changed, so the checksum has the same value all game long. An entry is the u32 tech id, f32 research points, u32 percent done
(100 or 0), f32 cost of all resources together, and one u32, 0 or 1, for each flag. The number of values after the id depends on the build:

| Builds | Values |
|---|---|
| 201020 to 201696 | 98 |
| 205665 to 208935 | 114 |
| 214822 to 254934 | 115 |
| 270052 to 386756 | 116 |
| 608133 to 608630 | 120 |

For other builds, try all numbers from 98 on: the right one explains by far the most frames. The place of each named flag of `techtree` is in `FLAGS` in the source file. The
others are about the state. Counted from 0 after the id, these are 1, and flipped if the technology's own flag has the same place: 3, 4, 6, 8, 9, 15, 18 for a card that arrived; also 23 for
finished research; 3, 4, 8, 9, 15 and, if the player had an entry before, 6 for a technology set to active by another one; 9 and 15 for one that only got an entry. Value 19 can be 1 as well.

Completing a technology adds its **effects**: u32 slot, u32 number of effects, then for each effect of `techtree`:

| Effect | Values, all u32 |
|---|---|
| `TechStatus` | 5, 8, [new entry], slot, 0x140275E3, status (0 unobtainable, 1 obtainable, 2 active), tech id, [effects of that technology if active], 5, 0xFFFFFFFF, 0x28 |
| `SetAge` | 4, 8, [new entry], slot, 0x140275E3, 2, tech id of the age from `civs`, its effects, 4, 0xFFFFFFFF, 8 |
| Target `Player` | kind, 2, kind, 0xFFFFFFFF, 0x22 |
| Target `ProtoUnit` | kind, 1, kind, unit or unit type, 0x21 (0x61 with `allactions`) |
| Target `Tech` | kind, 4, [new entry], kind, tech id, 0x24 |
| No target | kind, 8, [new entry], kind, 0xFFFFFFFF, 0x28 |

- The kinds are in `EFFECTS` in the source file. Units and unit types share one list of names in the replay, a `TM` chunk that starts with the units.
- Effects on units or technologies that the build does not have are not counted, nor is a `SetName` without a new name. Names are compared without regard to case.
- **New entry**: when an effect mentions a technology that the player has no entry of, one is made: u32 tech id twice, then only the flags (values 3 and on), with 9 and 15 set. For a
  `SetName` this is the technology in `tech` or `reqtech`. The tech status at the start (section 3.6) says which entries exist: those whose slot is not 0.
- **Research and ages** finish after the listing of the frame: listing, then effects. The next frame lists the technology and those it changed. **Shipments** arrive before it: effects,
  then a listing that already has the card.

Technologies with the same effects (Gill Nets and other fishing upgrades, for example) give the same value. The entry in the next frame tells them apart; if that cannot be read, neither is reported.
A match says that something was completed. **No match means nothing**: not every frame can be computed.

Checked with 1,484 games of builds 201020 to 608630. 984 of them have messages in English: of their "improvement complete" messages 12,606 of 13,998 were found in the checksums,
of the "Shipment has arrived" messages 2,890 of 4,094 (most shipments have none) and of the ages reached 3,324 of 3,437, 10 to 100 ms after the message, twice up to 200. In the other direction, 16 of 12,642 technologies had
no message at that moment (all of them Veteran Doppelsoldners, which have none; the next frame lists them) and none of 3,277 ages. The player was right in 15,496 of 15,496. 194 names differ from the message; all look like names that were
changed since, and in none of the cases had the player ordered anything with the name in the message. With the checksums scrambled, 0 of 2,245 frames matched.

Not explained: effects on `techWithFlag` (Statehood), cards that other technologies have as a prerequisite, revolutions, and technologies whose cost or
research time was changed during the game, which spoils only the entry. Research that is accepted also changes checksum 7, one frame after the click, for ages up to the
Commerce Age and the first market upgrades; its values are not decoded.

## 5. Command prefix

Every command starts with this, then its payload:

| Type | Field | Description |
|---|---|---|
| u8 | | 1 |
| u32 | `command_id` | |
| i32 x 3 | `cancel_a`, `cancel_b`, `cancel_c` | Command 14 only |
| u8 | `command_code` | The command id again |
| u32 | `player_slot_id` | |
| 12 bytes | | Unknown |
| u32 | `has_extra` | If 1, one more u32 follows |
| u32 | `order_type` | 0 or 2 adds two bytes to command 2; 0 adds one to command 12 |
| u32 | `selected_count` | At most 500 |
| u32 each | `selected_ids` | The units or building given the order |
| u32 | `position_count` | |
| f32 x 3 each | `positions` | The destination of a ground move is here |
| u32 | `flag_bytes` | 2 or 4 |
| ... | `order_flags` | That many bytes |
| 17 bytes | | 1 unknown, 12 of zero, 4 of FF |
| i32 | `ai_plan_id` | AI plan that gave the order; -1 for people |

`order_flags` bit 0x1 is clear only on moves aimed at an entity. Bit 0x2 means **queued** after earlier orders (shift held; commands 0, 3 and 12). The upper half
means something else for each command and is listed there.

An entity id is `generation * 0x40000 + index`.

## 6. Commands

**CONFIRMED:** shown by a controlled test game or by agreement across all replays. **UNSEEN:** never found; the size comes from an older community parser.

Fields named `unknown_N` have no known meaning; N is the offset. "Always" means in every replay studied.

### Cmd 0 — `move` — CONFIRMED

Move or act on an entity. Also sent, as a copy, right after set_gather_point with gather_point 0.

**Seen in builds:** all 40 builds tested

**Payload:** 32 bytes, 24 up to build 174943

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `target_entity_id` | 0xFFFFFFFF for a move to a place on the ground |
| 4 | f32 | `unknown_4` | 0 in all but 70 of the moves seen. Those hold 2.5, 5, 8 or 15 and have order flag 0x00020000 set; perhaps a distance |
| 8 | f32 | `x` | Where the player clicked on the target entity. All -1.0 for a ground move, whose destination is the entry in the prefix field `positions` |
| 12 | f32 | `y` |  |
| 16 | f32 | `z` |  |
| 20 | f32 | `unknown_20` | Always 1.0 |
| 24 | i32 | `unknown_24` | Always -1. From build 178653 on |
| 28 | i32 | `unknown_28` | Always -1. From build 178653 on |

| Order flag | Meaning |
|---|---|
| `0x00040000` | attack-move |
| `0x00010000` | patrol |
| `0x00020000` | unknown; set whenever unknown_4 is not 0 |

- A ground move's destination is the entry in the prefix field `positions`, not the payload. A few entity moves
  carry no coordinates at all.
- About 40% of moves target an entity.
- The move sent right after a `set_gather_point` with `interact_subtype` 0, with the same building selected, is a copy
  of that command and not a unit order.

### Cmd 1 — `research` — CONFIRMED

Research a tech. Includes age-ups, politicians and revolutions.

**Seen in builds:** all 40 builds tested

**Payload:** 4 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `tech_id` | Index into the tech table |

- An order can be repeated or fail, see section 4.5.

### Cmd 2 — `train` — CONFIRMED

Train units, or send a home city shipment when proto_id is 0xFFFFFFFF.

**Seen in builds:** all 40 builds tested

**Payload:** 14 bytes, +2 only if `order_type` is 0 or 2 (+1 in builds 154583 to 201696, nothing before), +4 only if the next bytes are FF FF FF FF

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `proto_id` | Unit type; 0xFFFFFFFF = home city shipment |
| 4 | u32 | `card_index` | Shipments only: position in the chosen deck, sorted by card age and then by position in the home city file of that build. Not the stored deck order |
| 8 | u8 | `unknown_8` | Always 255 |
| 9 | u8 | `count` | Units ordered by this click: 1, or 5 with shift held |
| 10 | u32 | `unknown_10` | Always 0xFFFFFFFF |
| 14 | u8 | `federal_card` | Only if `order_type` is 0 or 2, from build 154583 on. 1 = card_index counts within the cards added by federal states (United States, Mexicans), not the deck |
| 15 | u8 | `unknown_15` | Only if `order_type` is 0 or 2, from build 205665 on. 1 in 6 shipments of Italians with card_index 7 or 8 (builds 208935, 270052 and 386756), else 0 |
| next | u32 | `trailer` | Only if the next bytes are FF FF FF FF. Present in builds 608482 and later. The first build that has it is unknown, so test for the bytes: another command would start with 01 |

- `proto_id` 0xFFFFFFFF is a shipment being **sent**. "X Shipment has arrived" follows 40 s later at normal speed.
- `card_index` counts from 0 through the deck chosen by command 66, sorted by card age, then by position in the civ's home city file, which is
  the order on screen. The file in the replay itself has the right order (section 3.6): of 2,204 names checked against the arrival message, all but
  the 17 of cards that the game announces under another name match. An AI player's deck 0 is stored empty; the AI fills it at the
  start of the game with one command 66 per card, and the same order applies.
- **Replays up to 199293** do not contain the home city files. With those of 201696, and three cards
  that were removed before it, 723 of 759 names in 76 games match the arrival message. Of the 36 others, 15 are from one Ottoman deck of 192285.
- With several shipments under way, each arrives 40 s after the one before, not 40 s after its order.
- `federal_card`: that list grows with the `AddHomeCityCard` effects of each state or Mexican revolution, in order of
  research. All 7 uses with an arrival message match.

### Cmd 3 — `train_build` — CONFIRMED

Place a building.

**Seen in builds:** all 40 builds tested

**Payload:** 44 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `proto_id` | Building type |
| 4 | f32 | `x` | Where it is placed |
| 8 | f32 | `y` |  |
| 12 | f32 | `z` |  |
| 16 | f32 | `facing_x` | Unit vector, (0, 0, -1) unless rotated or on a wall |
| 20 | f32 | `facing_y` |  |
| 24 | f32 | `facing_z` |  |
| 28 | u32 | `unknown_28` | Always 0xFFFFFFFF |
| 32 | u32 | `unknown_32` | Always 0xFFFFFFFF |
| 36 | u32 | `socket_type` | Trading Posts only: 17 = trade route, 18 = native settlement; else 0xFFFFFFFF |
| 40 | u32 | `socket_id` | Trade route number, or the civ id of the natives |

- Also used by an explorer who builds a Trading Post.

### Cmd 4 — `set_gather_point` — CONFIRMED

Set where a building sends what it makes.

**Seen in builds:** all 40 builds tested

**Payload:** 25 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | f32 | `x` | The point; all -1.0 when aimed at an entity |
| 4 | f32 | `y` |  |
| 8 | f32 | `z` |  |
| 12 | u32 | `interact_subtype` | See `gather_point` below |
| 16 | i32 | `target_flag` | -2 = a place, 0 = an entity, -1 = the "Economy Gather Point" game option, sent by each human as a multiplayer game starts |
| 20 | u32 | `target_entity` | 0xFFFFFFFF = none |
| 24 | u8 | `interact_mode` | 3, except for the game option: 0 = off, 1 = all buildings, 2 = only Town Centers |

| `interact_subtype` | Gather point |
|---|---|
| 0 | all (right-click); a copy as command 0 follows on the same tick |
| 1 | economic |
| 2 | military |
| 3 | home city shipments (likely) |

### Cmd 6 — `unknown_6` — UNSEEN

Never seen in a replay. The size comes from an older community parser.

**Payload:** 36 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | bytes x 36 | `unknown_0` |  |

### Cmd 7 — `delete` — CONFIRMED

Delete the selected units or building.

**Seen in builds:** 29 of the 40 builds tested, from 132912 to 608630; the JSON file lists them

**Payload:** 1 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u8 | `flag` |  |

### Cmd 9 — `stop` — CONFIRMED

Stop.

**Seen in builds:** 12 of the 40 builds tested, from 134624 to 608630; the JSON file lists them

**Payload:** none

### Cmd 12 — `ability` — CONFIRMED

Use an ability.

**Seen in builds:** all 40 builds tested

**Payload:** 36 bytes, +1 only if `order_type` is 0 and from build 149565 on

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `command_index` | Position of the ability in abilities.xml, one list for all civs, different per build |
| 4 | f32 | `x` | Target place |
| 8 | f32 | `y` |  |
| 12 | f32 | `z` |  |
| 16 | f32 | `x_copy` | Always equal to the target place |
| 20 | f32 | `y_copy` |  |
| 24 | f32 | `z_copy` |  |
| 28 | u32 | `target_entity_id` | 0xFFFFFFFF = none |
| 32 | u32 | `power_id` | Position in powers.xml; set only by AI players, else 0xFFFFFFFF |
| 36 | u8 | `unknown_36` | Only if `order_type` is 0, from build 149565 on. Always 0 or 1 |

- `command_index` is the position of the `<ability>` element in `abilities/abilities.xml`, counted from 0 through the
  whole file. The element around it names the unit.
- **By build:** checked against ability messages in chat for 386756 and 608630. In 178653 to 357687, indices
  up to 133 agree with 386756; later ones drift, and the parser leaves them unnamed. Up to 174943 the list is another one
  and no index is named: 91 belongs to the Explorer up to 158884.

### Cmd 13 — `market_trade` — CONFIRMED

Buy or sell at the market.

**Seen in builds:** all 40 builds tested except 132601, 136097

**Payload:** 12 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `resource_type` | See `resource`, section 8 |
| 4 | u32 | `unknown_4` |  |
| 8 | f32 | `amount` | Positive = buy, negative = sell |

### Cmd 14 — `cancel` — CONFIRMED

Cancel a shipment, or eject garrisoned units. It has no payload: the three words come early in the prefix.

**Seen in builds:** all 40 builds tested

**Payload:** none

| Order flag | Meaning |
|---|---|
| `0x00040000` | shipment cancel: cancel_a is the id of the queued item, cancel_b the card_index |

| Form | How to tell | `cancel_a` | `cancel_b` | `cancel_c` |
|---|---|---|---|---|
| shipment | order flag `0x00040000` set | id of the queued item | `card_index` as in command 2 | 0 |
| eject one unit | flag clear, `cancel_a` is not -1 | the building; the selection is the unit that leaves | -1 | -1 |
| eject all | flag clear | -1 | -1 | -1 |

### Cmd 16 — `resign` — CONFIRMED

Resign.

**Seen in builds:** all 40 builds tested

**Payload:** 13 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `out_slot_id` | The player who is out |
| 4 | u32 | `resign_slot_id` | Same as player_slot_id in multiplayer, 0xFFFFFFFF in single player |
| 8 | u32 | `count` | Number of players still there, when one dropped out. 0xFFFFFFFF in single player |
| 12 | u8 | `dropped_out` | 0: the sender resigns. 1: `out_slot_id` left without resigning, and every player still there sends one command about it |

### Cmd 18 — `garrison` — CONFIRMED

Garrison the selected units.

**Seen in builds:** 169326, 305820, 357687, 386756, 608630

**Payload:** 4 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `target_entity_id` |  |

### Cmd 19 — `tribute` — CONFIRMED

Send resources to another player.

**Seen in builds:** 386756, 608630

**Payload:** 17 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `resource_type` | See `resource`, section 8 |
| 4 | u32 | `recipient_slot` |  |
| 8 | f32 | `amount` |  |
| 12 | f32 | `tax_amount` |  |
| 16 | u8 | `flag` | 1 on the first resource of one send, 0 on the others |

- One command per resource. Three resources sent with one click gave three commands at the same time, with flags 1, 0, 0.
- The tax was 20% in the Exploration Age and 14% after three age-ups: each age takes off 2 points (`tributePenalty` in `techtreey.xml`).

### Cmd 23 — `wall_to_gate_transform` — CONFIRMED

Turn a wall section into a gate, or another building into another type.

**Seen in builds:** 18 builds, from 151394 to 608630; the JSON file lists them

**Payload:** 6 bytes, 5 in build 151394

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `target_proto_id` | The new type: 482 or 2663 |
| 4 | u8 | `transform_flag` | Always 1 |
| 5 | u8 | `extra_flag` | Always 1. Missing in 151394, there from 155704 on |

- 482 is `CWallGate`. Its number depends on the build in principle; it is 482 in 386756 and 608630.
- The command is more general than its name: in 608482 it also turned a building of an Ethiopian player into 2663, `deMountainChapel`.

### Cmd 24 — `unknown_24` — UNSEEN

Never seen in a replay. The size comes from an older community parser.

**Payload:** 12 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | bytes x 12 | `unknown_0` |  |

### Cmd 25 — `change_mode` — CONFIRMED

Switch a building or unit mode: ceremonies, shrines, factories and the like.

**Seen in builds:** 29 of the 40 builds tested, from 135159 to 608630; the JSON file lists them

**Payload:** 6 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u16 | `prefix` | 0xFFFF for humans. AI players also send 0x01FF, with no mode |
| 2 | i32 | `mode_id` | Position in protounitcommands.xml; only appended to between builds. -1 with prefix 0x01FF |

- `mode_id` is the position in `protounitcommands.xml`. The names there are slot labels, to be read together with the
  civ: `WonderMingArmy` for Aztecs is a Community Plaza ceremony.
- **By build:** between 386756 and 608630 the file only gained entries at the end. In 608630, AI players also send real
  mode ids; in earlier builds they were only seen with prefix 0x01FF and -1.

### Cmd 26 — `unknown_26` — UNSEEN

Never seen in a replay. The size comes from an older community parser. In parsers for Age of Mythology: Retold, which shares many ids, 26 changes the diplomacy (u8 stance, u32 player: 5 bytes), so the size here may be wrong.

**Payload:** 4 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | bytes x 4 | `unknown_0` |  |

### Cmd 34 — `town_bell` — CONFIRMED

Ring the town bell.

**Seen in builds:** 154583, 192285, 270052, 305820, 357687, 386756, 608630

**Payload:** none

| Order flag | Meaning |
|---|---|
| `0x00010000` | bell on, villagers garrison |
| `0x00020000` | bell off, back to work |

### Cmd 35 — `auto_scout` — CONFIRMED

Turn on auto-scouting.

**Seen in builds:** 194071, 386756, 608630

**Payload:** 4 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `unknown_0` |  |

### Cmd 37 — `control_group` — CONFIRMED

Add a unit to a control group (one command per unit), or take units out. The game sends the removal by itself when a unit dies. Recalling a group sends nothing.

**Seen in builds:** all 40 builds tested

**Payload:** 5 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u8 | `action_type` | 1 = add, 0 = remove |
| 1 | u32 | `group` |  |

### Cmd 41 — `ai_chat` — CONFIRMED

A line from an AI player, one command per recipient, or a request to an allied AI from the diplomacy panel.
`selected_ids` holds player slots here.

**Seen in builds:** 386756, 608630

**Payload:** 45 bytes, plus 4 per value

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `kind` | 3 = line from an AI, 1 = request to an AI |
| 4 | u32 | `request_id` | See `ai_request` below; 0 in a line from an AI |
| 8 | u32 | `argument_type` | In a request: 0 resource, 1 strategy, 3 unit type, 5 position or nothing |
| 12 | i32 | `unknown_12` | Always -1 |
| 16 | u32 | `unknown_16` | Always 0 |
| 20 | u32 | `prompt_id` | Order of first appearance of the tag name in chatsets.xml, different per build. 0xFFFFFFFF in a request |
| 24 | u32 | `unknown_24` | Always 0 |
| 28 | u32 | `value_count` | 0 from an AI, 1 in a request |
| 32 | u32 x value_count | `values` | The resource, strategy or unit type |
| 32 + 4n | u8 | `has_position` | Requests always have 1 |
| 33 + 4n | f32 | `x` | Uninitialized memory unless has_position is 1 |
| 37 + 4n | f32 | `y` |  |
| 41 + 4n | f32 | `z` |  |

| `ai_request` | Button | Argument |
|---|---|---|
| 1 | attack | position |
| 3 | tribute | resource |
| 4 | tribute over time | resource |
| 5 | cancel all | nothing |
| 7 | train units | unit type; 2698 was infantry |
| 8 | strategy | strategy; 1 was the quick attack |
| 9 | destroy a building | position |

- `prompt_id` counts the distinct `<Tag name="...">` of `Game/AI/chatsets.xml` in order of first appearance. A 100 wood
  tribute to an AI is answered 17 ms later by prompt 113, `ToAllyThanksForWood`.
- Names of prompts 91, 100 and 136 are tentative.
- Requests come from one test game with one click per button. Fields a request does not use keep the value of an earlier
  request: "cancel all" carried the position of the "destroy" before it. 2 and 6 were not seen.
- Never seen in games without AI players.

### Cmd 44 — `cheat` — CONFIRMED

A cheat code was entered. Single player only.

**Seen in builds:** 386756, 608630

**Payload:** 8 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `cheat_id` | See `cheat` below |
| 4 | u32 | `unknown_b` | 2 from slot 1, 1 from slot 0 |

- **By build:** all phrases were typed on 608630. The list is part of the executable and may shift. 386756 replays contain only 33 and 9.
- 36 to 42 and 56 to 62 were not typed; they fill the gaps up to the next known phrase exactly. 13 was not typed either: it
  is the only id left for the only phrase left in a public list of all 64.
- 7 wins the match at once. 22 had no visible effect.

| `cheat` | Phrase |
|---|---|
| 0 | medium rare please |
| 1 | &lt;censored&gt; |
| 2 | give me liberty or give me coin |
| 3 | trade plz |
| 4 | nova & orion |
| 5 | A recent study indicated that 100% of herdables are obese |
| 6 | x marks the spot |
| 7 | blah blah blah |
| 8 | this is too hard |
| 9 | speed always wins |
| 10 | sooo good |
| 11 | o Canada 2005 |
| 12 | wee ooh wee ooh |
| 13 | tuck tuck tuck |
| 14 | where's that axe? |
| 15 | ya gotta make do with what ya got |
| 16 | we &lt;3 fluffy!1! |
| 17 | wuv woo vol.2 |
| 18 | don't kick the pitbull |
| 19 | mustard relish and burning oil |
| 20 | ding ding ding |
| 21 | a whole lot of love |
| 22 | ms screenshot toggle |
| 23 | cowhax |
| 24 | social media |
| 25 | I spit on you |
| 26 | trojan cow |
| 27 | honey badger don't give a |
| 28 | the king of all beasts |
| 29 | red pocket |
| 30 | granny nanny |
| 31 | venividivinci |
| 32 | release the hounds |
| 33 | devasd |
| 34 | mercator |
| 35 | all your base are belong to us 0 |
| 36 | all your base are belong to us 1 |
| 37 | all your base are belong to us 2 |
| 38 | all your base are belong to us 3 |
| 39 | all your base are belong to us 4 |
| 40 | all your base are belong to us 5 |
| 41 | all your base are belong to us 6 |
| 42 | all your base are belong to us 7 |
| 43 | all your base are belong to us 8 |
| 44 | safari |
| 45 | feeling whelmed now? |
| 46 | flying dutchman |
| 47 | I don't exist |
| 48 | snowproblem |
| 49 | frozenfatih |
| 50 | huehuehue |
| 51 | anyportinastorm |
| 52 | capybaranation |
| 53 | doppelgaenger |
| 54 | removethiscivfromthegame |
| 55 | freerefill1 |
| 56 | freerefill2 |
| 57 | freerefill3 |
| 58 | freerefill4 |
| 59 | freerefill5 |
| 60 | freerefill6 |
| 61 | freerefill7 |
| 62 | freerefill8 |
| 63 | powerranger |

### Cmd 46 — `production_queue` — CONFIRMED

Cancel a queued item or toggle autoqueue, at the selected building.

**Seen in builds:** all 40 builds tested

**Payload:** 8 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `payload_a` | Rises through the game; probably the id of the queued item |
| 4 | u32 | `payload_b` | 0xFFFFFFFF = item cancelled; equal to payload_a = autoqueue toggled, which rests on one test |

- The building is the selected one in the prefix.
- The cancel form was clicked in controlled games. The autoqueue form (about 5% of uses) rests on one test.

### Cmd 48 — `ransom_confirm` — CONFIRMED

The ransom of an explorer went through. Follows trigger_ability 54.

**Seen in builds:** 18 of the 40 builds tested, from 154583 to 608630; the JSON file lists them

**Payload:** 9 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `tc_entity_id` | Town Center where the explorer returns |
| 4 | u32 | `killer_entity_id` |  |
| 8 | u8 | `killer_slot` |  |

- Follows command 62 with ability 54 from the same player by 150 to 300 ms. Many of those have no 48 after them, probably
  because the ransom failed.

### Cmd 53 — `set_stance` — CONFIRMED

Set the stance or formation of units.

**Seen in builds:** all 40 builds tested except 136097, 152776, 155704

**Payload:** 8 bytes in builds up to 386756, 12 bytes in builds from 608482

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `stance_id` | See `stance`, section 8 |
| 4 | u32 | `unknown_4` | Builds up to 386756. Uninitialized memory |
| 4 | u32 | `unit_proto_id` | Builds from 608482. Type of the selected unit |
| 8 | u32 | `unknown_8` | Builds from 608482. Uninitialized memory |

- The build where the payload grew from 8 to 12 bytes lies somewhere from 386757 to 608482. For a build in that gap, take 12 bytes only if a plausible command starts at +12 and not at +8.

- Uninitialized bytes hold leftovers such as parts of strings. Ignore them.

### Cmd 57 — `set_trade_route_resource` — CONFIRMED

Choose what a trade route Trading Post receives.

**Seen in builds:** 18 of the 40 builds tested, from 132912 to 608630; the JSON file lists them

**Payload:** 12 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u16 | `tp_entity_id` | The Trading Post |
| 2 | u16 | `tp_slot_offset` | 4 x its slot in a per-player building array |
| 4 | u32 | `unknown_4` | Always 0 |
| 8 | u16 | `crate_proto_id` | Type of the crate it will get |
| 10 | u16 | `unknown_10` | Always 0 |

- One command per selected Trading Post. The crates are those in the `<unitmultiples>` table of `traderoutes.xml`.

### Cmd 58 — `auto_repair` — CONFIRMED

Turn on auto-repair. The game turns it off without a command.

**Seen in builds:** 20 of the 40 builds tested, from 149565 to 608630; the JSON file lists them

**Payload:** 4 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `entity_id` | The building |

- Every use by the recording player comes 0.15 to 0.4 s after the message "Auto-Repair Enabled." There is no command for
  "Auto-Repair Disabled."

### Cmd 61 — `set_shipment_point` — CONFIRMED

Set where shipments arrive.

**Seen in builds:** all 40 builds tested except 152776, 155704, 174943, 194799, 205665, 207050

**Payload:** 8 bytes, 4 up to build 161253

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `entity_id` | The building |
| 4 | u32 | `shipment_type` | See `shipment_type`, section 8. From build 169326 on |

### Cmd 62 — `trigger_ability` — CONFIRMED

Use a building ability such as ransom or levy.

**Seen in builds:** all 40 builds tested except 136097, 152776, 169326, 174943, 201020, 208935

**Payload:** 4 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `ability_id` | See `triggered_ability` below |

| `triggered_ability` | Ability | Followed by |
|---|---|---|
| 54 | Ransom explorer | command 48 |
| 70 | Levy | command 63 |
| 71 | Levy (Portuguese) | command 63 |
| 94 | Sentry Uprising (Chinese, Japanese) | command 63 |
| 95 | Town Defense (Chinese, Japanese) | command 63 |
| 98 | Sentry Uprising (Indians) | command 63 |
| 99 | Town Defense (Indians) | command 63 |
| 129 | Levy (Ottoman) | command 63 |
| 150 | Outpost Levy (United States) | command 63 |
| 163 | Trading Post Wagon (United States) | command 63 |
| 188 | Community Plaza (Hausa) | command 63 |

### Cmd 63 — `triggered_spawn` — CONFIRMED

What a trigger_ability produced.

**Seen in builds:** 32 of the 40 builds tested, from 132601 to 386756; the JSON file lists them

**Payload:** 16 bytes, 12 up to build 151394

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `proto_id` |  |
| 4 | u32 | `entity_id` | Usually the building that did it |
| 8 | u32 | `civ_group` | 1 United States, 4 Asian, 5 Hausa, 6 European |
| 12 | u32 | `modifier_id` | The ability_id behind it. From build 154583 on |

- `civ_group` 12 was seen once, for Portuguese.

### Cmd 64 — `trade_monopoly` — CONFIRMED

Start the Trade Monopoly countdown. It ends the match in a win after 5 minutes unless enough Trading Posts are lost.

**Seen in builds:** 608630

**Payload:** none

- One test: clicked at 7:04 on a Trading Post, with 5 of 9 sites held. The game answers "Team … has 5 Trading Posts and will win
  in 05:00". Nothing is selected in the command.

### Cmd 65 — `unknown_65` — UNSEEN

Never seen in a replay. The size comes from an older community parser.

**Payload:** 4 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | bytes x 4 | `unknown_0` |  |

### Cmd 66 — `deck_select` — CONFIRMED

Choose a home city deck.

**Seen in builds:** all 40 builds tested

**Payload:** 8 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `deck_id` |  |
| 4 | u32 | `card_id` | Tech id of a card that an AI player adds to the deck, 0xFFFFFFFF when a deck is picked |

### Cmd 67 — `move_all_military` — CONFIRMED

Send all military units to a place, whatever is selected: the "Move all Military" hotkey.

**Seen in builds:** 11 of the 40 builds tested, from 154583 to 608630; the JSON file lists them

**Payload:** 12 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | f32 | `x` | Where to; y is the height of the ground, or -1.0 |
| 4 | f32 | `y` |  |
| 8 | f32 | `z` |  |

- The prefix lists no units, so the replay does not say which ones went.
- Clicked in a test game on 608630 in which it was the only order. The hotkey is Alt+Y in the legacy layout.

### Cmd 71 — `sell_livestock` — CONFIRMED

Sell the selected animal, at a livestock market or elsewhere. One animal is selected in all 266 orders seen. The amount is not in the file.

**Seen in builds:** 169326, 181902, 194799, 201020, 214822, 270052, 305820, 386756

**Payload:** 4 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `resource_type` | What it is sold for: 0 coin, 1 wood. See `resource`, section 8 |

### Cmd 72 — `chaos_ability_tokens` — CONFIRMED

Two in a row follow the Chaos ability of Hausa and Ethiopians.

**Seen in builds:** 169326, 181902, 194799, 201020, 214822, 270052, 305820, 386756

**Payload:** 16 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `effect_code` | Always 44 |
| 4 | u32 | `entity_id` | The spawned token |
| 8 | u32 | `unknown_id` | Constant per player and game |
| 12 | f32 | `unknown_12` | Always -1.0 |

- Two commands with consecutive entity ids, 130 to 390 ms after the same player used Chaos (command 12).

### Cmd 73 — `toggle_garrison_mode` — CONFIRMED

Switch the selected building between gathering and garrisoning its gatherers, such as a Hacienda. The command is the same in both directions.

**Seen in builds:** 270052, 608630

**Payload:** none

- Two clicks on a Hacienda, on and off again, gave identical commands. The state has to be counted.
- What the Hacienda gathers or produces is `change_mode`.

### Cmd 78 — `pay_foundation` — CONFIRMED

Pay for the selected foundation, placed for free by an Architect, so that villagers can build it.

**Seen in builds:** 208935, 270052, 305820, 386756, 608630

**Payload:** none

- One test: an Italian Architect placed a Market, then the button was clicked with the foundation selected.

### Cmd 79 — `build_tp_socket` — CONFIRMED

Build a Trading Post without the explorer.

**Seen in builds:** 226593, 234693, 254934, 270052, 305820, 357687, 386756

**Payload:** none

### Cmd 80 — `lombard_deposit` — CONFIRMED

Deposit resources in the Lombards. One click deposits 250; 300 in 2022.

**Seen in builds:** 208935, 270052, 305820, 386756, 608630

**Payload:** 8 bytes

| Offset | Type | Field | Description |
|---|---|---|---|
| 0 | u32 | `resource_type` | See `resource`, section 8 |
| 4 | f32 | `amount` | 300 in a game from August 2022 (build 208935), 250 since |

- Three clicks (food, wood, coin) gave resources 2, 1 and 0. Nothing tells which Lombard was used.

## 7. Losses

No command says that a unit died, but two traces do:

1. **Command 37 with `action_type` 0 for one unit**, and no other command 37 of that player within 60 ms that adds
   units. The game sends it when a unit in a control group dies. A living unit is in it now and then, when the player
   takes it out of the group; it soon appears again in an order or selection.
2. **A gap in the orders.** `selected_ids` lists only units that exist. When a group gets a new order and a few of its units
   are missing (at most as many as are still there, and at least two are), these units are gone if they never appear again and are in no control group.

Test: 296 games, with the recording player's selections held back. Of 16,136 units found by the first trace, 0.1% were
selected later, so were alive; of 4,780 found by the second, 2.5%. Units outside control groups that got no more orders
leave neither trace, so a count is a minimum. `src/fights.rs` has the code.

## 8. Lists

### 8.1 Civs

Ids are positions in `civs.xml`, counted from 1. Up to 45 they are the same in all builds tested. **46 and 47 have this meaning only from build 608630**; before that they were native civs.

| Id | Civ |
|---|---|
| 1 | Spanish |
| 2 | British |
| 3 | French |
| 4 | Portuguese |
| 5 | Dutch |
| 6 | Russians |
| 7 | Germans |
| 8 | Ottomans |
| 15 | Haudenosaunee |
| 16 | Lakota |
| 17 | Aztecs |
| 19 | Japanese |
| 20 | Chinese |
| 21 | Indians |
| 27 | Inca |
| 28 | Swedes |
| 38 | United States |
| 39 | Ethiopians |
| 40 | Hausa |
| 42 | Mexicans |
| 44 | Italians |
| 45 | Maltese |
| 46 | Danes |
| 47 | Poles |

### 8.2 Stances

Positions in `battle.xml`. 37 exists only in build 608630. 0 was never seen in a replay.

| Id | Stance |
|---|---|
| 0 | Default |
| 1 | Stealth |
| 2 | Bombard |
| 3 | Limber |
| 4 | Volley |
| 5 | InfantryStagger |
| 6 | CavalryStagger |
| 7 | InfantryMelee |
| 8 | CavalryMelee |
| 9 | Trample |
| 10 | Cover |
| 11 | InfantryDefend |
| 12 | CavalryDefend |
| 13 | StandGround |
| 14 | ShipNormal |
| 15 | ShipLine |
| 16 | ShipWedge |
| 17 | ShipSquare |
| 18 | ShipCircle |
| 19 | VolleyPirate |
| 20 | CavalryMeleeLance |
| 21 | NizamDefend |
| 22 | NizamStandGround |
| 23 | ShipNoFormation |
| 24 | QuakerGunCulverin |
| 25 | QuakerGunFalconet |
| 26 | QuakerGunGatlingGun |
| 27 | QuakerGunMortar |
| 28 | QuakerGunHorseArtillery |
| 29 | QuakerGunHeavyCannon |
| 30 | SolidShot |
| 31 | ExplosiveShot |
| 32 | GriotMallets |
| 33 | GriotHands |
| 34 | GriotNoSound |
| 35 | GriotTrumpet |
| 36 | VolleyInsurgente |
| 37 | ShipStealth |

### 8.3 Small lists

| List | Values |
|---|---|
| `resource` | 0 coin, 1 wood, 2 food |
| `shipment_type` | 0 economic, 1 military, 2 both |
| `age` | 0 Exploration Age, 1 Commerce Age, 2 Fortress Age, 3 Industrial Age, 4 Imperial Age, 5 Post-Imperial Age |
| `difficulty` | 0 Easy, 1 Standard, 2 Moderate, 3 Hard, 4 Hardest, 5 Extreme |
| `game_speed` | 0 Slow, 1 Normal, 2 Fast |

## 9. Open questions

- Command 0: the distance-like number in 70 moves.
- Commands 6, 24, 26 and 65: never seen.
- The build in which `train` and `set_stance` grew. A replay from any build between 386757 and 608481 would help.
- Checksums: only 1 and 16 are described, and frames with several events are not read.
- World state: most of the player blocks, map triggers and the AI memory.
