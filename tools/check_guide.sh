#!/usr/bin/env bash
# Runs every example of docs/USING.md on the sample replay, with the packages in dist/. All must print the same build orders.
# Needs an empty folder outside the repository, and Python, Node.js, Go, .NET, jq and Rust.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$1"
cd "$1"
python - "$repo/docs/USING.md" <<'PY'
import re, sys
files = {"python": "example.py", "js": "example.mjs", "sh": "example.sh", "csharp": "Program.cs", "go": "main.go", "rust": "main.rs"}
text = open(sys.argv[1], encoding="utf-8").read()
for language, code in re.findall(r"```(\w+)\n(.*?)```", text, re.S):
    if language in files:  # the first example of each language
        open(files.pop(language), "w", encoding="utf-8", newline="\n").write(code)
assert not files, files
PY
cp "$repo/web/sample.age3yrec" game.age3Yrec
export PYTHONUTF8=1

# The file names in the guide must be those of the packages.
wheel=$(grep -om1 'aoe3_replay-[^/ ]*\.whl' "$repo/docs/USING.md")
tarball=$(grep -om1 'aoe3-replay-[0-9][^/ ]*\.tgz' "$repo/docs/USING.md")
grep -q "$wheel" "$repo/README.md" && grep -q "$tarball" "$repo/README.md"
python -m pip install --quiet "$repo/dist/$wheel"
npm init -y > /dev/null
cp "$repo/dist/$tarball" .
npm install --silent "./$tarball"
cargo install --quiet --locked --path "$repo" --root .
export PATH="$PWD/bin:$PATH"

python example.py > python.txt
node example.mjs > js.txt
bash example.sh > sh.txt
mkdir -p go cs && mv main.go go
cp game.age3Yrec go && (cd go && go mod init example 2> /dev/null && go run .) > go.txt
(cd cs && dotnet new console --name example --output . --force > /dev/null)
mv Program.cs cs
cp game.age3Yrec cs && (cd cs && dotnet run) > cs.txt
cargo new --quiet --name example rs && cp main.rs rs/src/main.rs && cp game.age3Yrec rs
(cd rs && cargo add --quiet aoe3_parser --path "$repo" --no-default-features && cargo run --quiet) > rs.txt

for file in python js sh go cs rs; do
  tr -d '\r' < $file.txt | tr -s ' ' > $file.clean
  test "$(wc -l < $file.clean)" = 22
  cmp python.clean $file.clean
done
cat python.txt

# Everything else a caller relies on: the full result, and errors for what is not a replay.
python - <<'PY'
import aoe3_replay
assert len(aoe3_replay.parse("game.age3Yrec", full=True)["actions"]) > 1000
data = open("game.age3Yrec", "rb").read()
assert aoe3_replay.parse(data)["players"]
for bad in (b"", b"not a replay", data[:20], data[:8] + b"\0" * 100):
    try:
        aoe3_replay.parse(bad)
    except aoe3_replay.ReplayError as error:
        print("rejected:", error)
    else:
        raise SystemExit("accepted a file that is not a replay")
PY
cat > errors.mjs <<'JS'
import { readFile } from 'node:fs/promises';
import { parse, ReplayError } from 'aoe3-replay';
const file = await readFile('game.age3Yrec');
if ((await parse(new Blob([file]), { full: true })).actions.length < 1000) throw new Error('orders are missing');
for (const bad of [new Uint8Array(0), new Uint8Array(100), file.subarray(0, 20)]) {
  const error = await parse(bad).then(() => null, (e) => e);
  if (!(error instanceof ReplayError)) throw new Error(`accepted a file that is not a replay: ${error}`);
}
JS
node errors.mjs
echo "All examples work."
