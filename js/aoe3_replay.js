// Reads replays of Age of Empires III: Definitive Edition (.age3Yrec), in Node.js and the browser.
// The fields of the result are described in docs/USING.md of https://github.com/horse-feed/aoe3-replay-parser.

/** The file is not a replay, or it is damaged. */
export class ReplayError extends Error {
  name = 'ReplayError';
}

let compiled;

async function compile() {
  const url = new URL('aoe3_parser.wasm', import.meta.url);
  if (url.protocol === 'file:') {
    const { readFile } = await import('node:fs/promises');
    return WebAssembly.compile(await readFile(url));
  }
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url} could not be loaded: ${response.status}`);
  return WebAssembly.compile(await response.arrayBuffer());
}

/** Parse a replay (Uint8Array, ArrayBuffer or File). Gives a summary, or with `full` everything, including each order. */
export async function parse(replay, { full = false } = {}) {
  const bytes = new Uint8Array(replay instanceof Blob ? await replay.arrayBuffer() : replay);
  compiled ??= compile().catch((error) => { compiled = undefined; throw error; });
  // A new instance per file, so that a damaged replay cannot disturb the next one.
  const { exports: call } = await WebAssembly.instantiate(await compiled, {});
  const result = () => new TextDecoder().decode(new Uint8Array(call.memory.buffer, call.result_ptr() >>> 0, call.result_len()));
  try {
    const start = call.alloc(bytes.length) >>> 0;
    new Uint8Array(call.memory.buffer, start, bytes.length).set(bytes);
    if (!call.parse(start, bytes.length)) throw new ReplayError(result());
    call[full ? 'full' : 'summary']();
  } catch (error) {
    if (error instanceof ReplayError) throw error;
    throw new ReplayError('the replay could not be read', { cause: error });
  }
  return JSON.parse(result());
}
