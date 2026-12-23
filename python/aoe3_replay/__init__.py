"""Reads replays of Age of Empires III: Definitive Edition (.age3Yrec).

    replay = aoe3_replay.parse("game.age3Yrec")

The fields are described in docs/USING.md of https://github.com/horse-feed/aoe3-replay-parser.
"""

import functools
import json
import os
from pathlib import Path

import wasmtime

__all__ = ["parse", "ReplayError"]


class ReplayError(ValueError):
    """The file is not a replay, or it is damaged."""


@functools.lru_cache(maxsize=None)
def _parser():
    config = wasmtime.Config()
    try:
        config.cache = True  # keeps the compiled parser on disk, so that the next start is fast
    except wasmtime.WasmtimeError:
        pass  # no place to write to
    engine = wasmtime.Engine(config)
    return engine, wasmtime.Module.from_file(engine, str(Path(__file__).with_name("aoe3_parser.wasm")))


def parse(replay, full=False):
    """Parse a replay, given as a path or as the bytes of the file.

    Returns a summary as a dict, or with `full=True` everything, including each order.
    """
    data = Path(replay).read_bytes() if isinstance(replay, (str, os.PathLike)) else bytes(replay)
    engine, module = _parser()
    # A new instance per file, so that a damaged replay cannot disturb the next one.
    store = wasmtime.Store(engine)
    call = wasmtime.Instance(store, module, []).exports(store)
    memory = call["memory"]

    def result():
        start = call["result_ptr"](store) & 0xFFFFFFFF
        return bytes(memory.read(store, start, start + call["result_len"](store))).decode("utf-8")

    try:
        start = call["alloc"](store, len(data)) & 0xFFFFFFFF
        memory.write(store, data, start)
        if not call["parse"](store, start, len(data)):
            raise ReplayError(result())
        call["full" if full else "summary"](store)
    except (wasmtime.Trap, wasmtime.WasmtimeError) as error:
        raise ReplayError("the replay could not be read") from error
    return json.loads(result())
