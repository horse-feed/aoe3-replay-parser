# Using the parser

Contents: [Python](#python) · [JavaScript](#javascript) · [Command line](#command-line) · [C#](#c) · [Go](#go) · [Rust](#rust) · [Other languages](#other-languages) ·
[The result](#the-result) · [English names](#english-names) · [Limits](#limits)

Every example here prints the players and the start of their build orders. Replays are in `Games\Age of Empires 3 DE\<number>\Savegame` in your Windows user folder.
The parser works offline and sends nothing anywhere.

## Python

Python 3.9 or later. Tested on Windows and Linux; macOS should work but is untested:

```
pip install https://horse-feed.github.io/aoe3-replay-parser/aoe3_replay-0.1.0-py3-none-any.whl
```

```python
import aoe3_replay

replay = aoe3_replay.parse("game.age3Yrec")
for player in replay["players"]:
    print(player["name"], player["civ"])
    for order in player["build_order"][:10]:
        print(" ", order["time_str"], order["action"], order["name"])
```

`parse` takes a path or the bytes of the file and returns a dict. A file that is not a replay raises `aoe3_replay.ReplayError`. The first call takes longer than later ones.

## JavaScript

In Node.js 18 or later:

```
npm install https://horse-feed.github.io/aoe3-replay-parser/aoe3-replay-0.1.0.tgz
```

```js
import { readFile } from 'node:fs/promises';
import { parse } from 'aoe3-replay';

const replay = await parse(await readFile('game.age3Yrec'));
for (const player of replay.players) {
  console.log(player.name, player.civ);
  for (const order of player.build_order.slice(0, 10)) console.log(' ', order.time_str, order.action, order.name);
}
```

In a web page, without installing anything:

```html
<input type="file" id="file">
<pre id="out"></pre>
<script type="module">
  import { parse } from 'https://horse-feed.github.io/aoe3-replay-parser/aoe3_replay.js';

  document.querySelector('#file').onchange = async (event) => {
    const replay = await parse(event.target.files[0]);
    document.querySelector('#out').textContent = replay.players.map((p) => `${p.name}: ${p.civ}`).join('\n');
  };
</script>
```

That address always has the newest version. For a page that should not change by itself, copy `aoe3_replay.js` and `aoe3_parser.wasm` from the npm package next to it.
Names and chat are written by strangers: insert them as text, never as HTML.

## Command line

Download the program for [Windows](https://github.com/horse-feed/aoe3-replay-parser/releases/latest/download/aoe3_parser-windows.exe) or [Linux](https://github.com/horse-feed/aoe3-replay-parser/releases/latest/download/aoe3_parser-linux) and rename it to `aoe3_parser.exe` or `aoe3_parser`.
It needs no installation. Windows may warn that it does not know the publisher, because the program is not signed. On Linux, run `chmod +x aoe3_parser` first.
The examples here expect it in a folder on the `PATH`; otherwise write out where it is.

On macOS, or to build it yourself, install [Rust](https://rustup.rs) and then:

```
cargo install --git https://github.com/horse-feed/aoe3-replay-parser aoe3_parser
```

| Command | Output |
|---|---|
| `aoe3_parser game.age3Yrec` | Overview as text |
| `aoe3_parser game.age3Yrec --bo` | Build orders as text |
| `aoe3_parser game.age3Yrec --summary` | JSON, described [below](#the-result) |
| `aoe3_parser game.age3Yrec --json` | JSON with every order |
| `aoe3_parser game.age3Yrec --map` | JSON with the starting map and its terrain |

JSON goes to the standard output as UTF-8, warnings to the standard error. The exit code is 1 if the file cannot be read. With [jq](https://jqlang.org):

```sh
aoe3_parser game.age3Yrec --summary | jq -r '.players[] | "\(.name) \(.civ)", (.build_order[:10][] | "  \(.time_str) \(.action) \(.name)")'
```

Any language that can start a program and read JSON can use this, as in the next two examples.

## C#

```csharp
using System.Diagnostics;
using System.Text;
using System.Text.Json;

var start = new ProcessStartInfo("aoe3_parser", new[] { "game.age3Yrec", "--summary" })
{
    RedirectStandardOutput = true,
    StandardOutputEncoding = Encoding.UTF8,
};
using var program = Process.Start(start)!;
using var replay = JsonDocument.Parse(program.StandardOutput.ReadToEnd());

foreach (var player in replay.RootElement.GetProperty("players").EnumerateArray())
{
    Console.WriteLine($"{player.GetProperty("name")} {player.GetProperty("civ")}");
    foreach (var order in player.GetProperty("build_order").EnumerateArray().Take(10))
        Console.WriteLine($"  {order.GetProperty("time_str")} {order.GetProperty("action")} {order.GetProperty("name")}");
}
```

## Go

```go
package main

import (
	"encoding/json"
	"fmt"
	"log"
	"os/exec"
)

type Replay struct {
	Players []struct {
		Name       string `json:"name"`
		Civ        string `json:"civ"`
		BuildOrder []struct {
			Time   string `json:"time_str"`
			Action string `json:"action"`
			Name   string `json:"name"`
		} `json:"build_order"`
	} `json:"players"`
}

func main() {
	out, err := exec.Command("aoe3_parser", "game.age3Yrec", "--summary").Output()
	if err != nil {
		log.Fatal(err)
	}
	var replay Replay
	if err := json.Unmarshal(out, &replay); err != nil {
		log.Fatal(err)
	}
	for _, p := range replay.Players {
		fmt.Println(p.Name, p.Civ)
		for _, o := range p.BuildOrder[:min(10, len(p.BuildOrder))] {
			fmt.Println(" ", o.Time, o.Action, o.Name)
		}
	}
}
```

## Rust

```
cargo add aoe3_parser --git https://github.com/horse-feed/aoe3-replay-parser --no-default-features
```

```rust
use aoe3_parser::analysis;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let replay = aoe3_parser::parse_replay("game.age3Yrec")?;
    for player in &replay.players {
        println!("{} {}", player.name, player.civ_name);
        for order in analysis::build_order(&replay.actions, player.slot_id, u32::MAX).iter().take(10) {
            println!("  {} {} {}", order.time_str, order.action, order.name);
        }
    }
    Ok(())
}
```

`aoe3_parser::summary::summary(&replay)` gives the JSON described below.

## Other languages

Either start the command line program, or load [`aoe3_parser.wasm`](https://horse-feed.github.io/aoe3-replay-parser/aoe3_parser.wasm) with a WebAssembly runtime such as Wasmtime,
which exists for Java, .NET, Go, Ruby, C and others. The file imports nothing. Pointers and lengths are 32-bit:

1. `alloc(length)` returns a pointer. Copy the replay to that place in `memory`.
2. `parse(pointer, length)` returns 1, or 0 if the file cannot be read.
3. After a 1, call `summary()` or `full()`.
4. `result_ptr()` and `result_len()` tell where the result is: JSON in UTF-8, or the error message after a 0.

[`python/aoe3_replay/__init__.py`](../python/aoe3_replay/__init__.py) does this in about 20 lines. Use a new instance for each replay.

To write a parser of your own, start from [replay_format.json](../spec/replay_format.json).

## The result

All packages give the same summary. Times are in milliseconds of game time unless the name says otherwise. Players are identified by `slot_id`.

| Field | Content |
|---|---|
| `build` | Build number of the game |
| `duration_seconds` | Length of the game |
| `resumed_at_ms` | For a game resumed from a save, the game time at which it started again, else 0. All times count from there |
| `settings` | Map, rules and the like. `map_file` is the map that was played |
| `players` | See below |
| `winner` | `name` and `slot_id`, or `team_name` and `surviving_players` in a team game. `null` if unknown |
| `chat` | `time`, `from_id` (0 for messages of the game), `to_id`, `message`. A message to several players is listed once for each |
| `fights` | `start`, `end`, place, and for each side the units known to be lost |
| `lost` | Units known to be lost, for each slot |
| `trade_income` | What trade routes paid: `time_ms`, `player_slot_id`, `route`, `resource`, `amount`. A few visits are missing |
| `map` | Size, starting objects, trade routes, terrain, and `treasures` with `collected_by` and `collected_ms` |
| `orders` | Moves and buildings for a moving map: time, slot, x, z, kind (0 move, 1 attack-move, 2 building), then units or building |
| `warnings` | For example that the game build is unknown or the file is cut off |

Each player:

| Field | Content |
|---|---|
| `slot_id`, `name`, `clan`, `civ`, `team_id`, `rating`, `ai` | |
| `resigned`, `resign_time`, `dropped_out` | `dropped_out` if the connection ended instead |
| `build_order` | Every order of the kinds `train`, `build`, `research`, `shipment`, `market` and `livestock`, with `time`, `time_str`, `name` and `count`. Buildings have `placed`, `build_result`, `begun_ms` and `finished_ms`, if that is known |
| `summary.age_ups`, `summary.researches` | `time` of the order and, if proven, `done_ms`, when it was finished |
| `summary.shipments` | `card`, `time`, `cancelled` and, if proven, `done_ms`, when it arrived |
| `summary.trained`, `summary.built` | Numbers ordered, by name |
| `summary.market_trades`, `summary.livestock_sales`, `summary.apm` | |
| `production` | Units that came out of a building, with `time_ms`, `count` and `source`: `trained`, `shipment`, `free` (nobody ordered them) or `unclear` (`trained` or `free`). Others are missing, mostly from large fights |
| `decks` | Cards of each deck, and whether it was `used` |

`full` gives the raw data instead: every order with its details, the selections and camera of the recording player, and the complete starting state. That is `parse(file, full=True)` in Python,
`parse(file, { full: true })` in JavaScript and `--json` on the command line. The details of an order are the fields of its command in [REPLAY_FORMAT.md](../spec/REPLAY_FORMAT.md#6-commands).

While the version starts with 0, fields can still change. [CHANGELOG.md](../CHANGELOG.md) lists what did.

## English names

Units, technologies and cards have the game's internal names, such as `Coureur` or `HCShipSkirmishers1`. [`names.json`](https://horse-feed.github.io/aoe3-replay-parser/names.json) has the English
ones: `units` for units and buildings, `techs` for technologies and cards. A few internal names are missing there.

```python
import json, urllib.request

names = json.load(urllib.request.urlopen("https://horse-feed.github.io/aoe3-replay-parser/names.json"))
print(names["units"]["Coureur"])  # Coureur des Bois
```

## Limits

A replay stores what players **ordered**, not what happened. A unit in `build_order` or `trained` was ordered; the order may have failed or been cancelled. Only fields named here as proven or certain
show results, and if one is missing, nothing follows from that. Resources and scores cannot be read.
