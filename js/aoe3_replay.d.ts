/** Thrown if the file is not a replay, or is damaged. */
export class ReplayError extends Error {}

/**
 * Parse a replay from the bytes of its file.
 * Gives a summary, or with `full` everything, including each order.
 * The fields are described in docs/USING.md of https://github.com/horse-feed/aoe3-replay-parser.
 */
export function parse(replay: Uint8Array | ArrayBuffer | Blob, options?: { full?: boolean }): Promise<any>;
