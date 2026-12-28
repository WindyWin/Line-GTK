import { join } from "@std/path";
import { ensurePrivateDir } from "./storage.ts";

// LINE's own artwork for the six standard reactions is not part of this app.
// It is read from LINE's Chrome extension on first run and cached.
const PACKAGE =
  "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=130.0&acceptformat=crx3&x=id%3Dophjlpahpchlmihnnnihgmmeilfjmjjc%26uc";
const ENTRY = /^static\/media\/icon_(100[1-6])_32x32\.[0-9a-f]+\.svg$/;
const MAX_PACKAGE = 40 * 1024 * 1024;
const MAX_ICON = 128 * 1024;
const KINDS: Record<string, string> = {
  "1001": "LOVE",
  "1002": "FUN",
  "1003": "NICE",
  "1004": "AMAZING",
  "1005": "OMG",
  "1006": "SAD",
};

export type StandardIcons = Record<string, string>;

function validSvg(bytes: Uint8Array): boolean {
  if (!bytes.length || bytes.length > MAX_ICON) return false;
  const text = new TextDecoder().decode(bytes).trim();
  return text.startsWith("<svg") && text.endsWith("</svg>") &&
    !/<script|<foreignObject|<!DOCTYPE|href\s*=\s*["'](?!#)/i.test(text);
}

async function inflate(data: Uint8Array): Promise<Uint8Array> {
  const stream = new Blob([data.slice()]).stream()
    .pipeThrough(new DecompressionStream("deflate-raw"));
  const chunks: Uint8Array[] = [];
  let length = 0;
  for await (const chunk of stream) {
    length += chunk.length;
    if (length > MAX_ICON) throw new Error("reaction_icon_too_large");
    chunks.push(chunk);
  }
  return new Uint8Array(
    await new Blob(chunks.map((c) => c.slice())).arrayBuffer(),
  );
}

/** Reads the six icons out of a CRX, which is a ZIP behind a signed header. */
export async function extractIcons(
  bytes: Uint8Array,
): Promise<Map<string, Uint8Array>> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let end = bytes.length - 22;
  while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) throw new Error("reaction_icons_bad_package");
  const count = view.getUint16(end + 10, true);
  const size = view.getUint32(end + 12, true);
  const offset = view.getUint32(end + 16, true);
  // ZIP offsets are counted from the ZIP's start, after the CRX header.
  const base = end - size - offset;
  const icons = new Map<string, Uint8Array>();
  let entry = base + offset;
  for (let i = 0; i < count; i++) {
    if (view.getUint32(entry, true) !== 0x02014b50) {
      throw new Error("reaction_icons_bad_package");
    }
    const method = view.getUint16(entry + 10, true);
    const packed = view.getUint32(entry + 20, true);
    const nameLength = view.getUint16(entry + 28, true);
    const local = base + view.getUint32(entry + 42, true);
    const name = new TextDecoder().decode(
      bytes.subarray(entry + 46, entry + 46 + nameLength),
    );
    entry += 46 + nameLength + view.getUint16(entry + 30, true) +
      view.getUint16(entry + 32, true);
    const match = ENTRY.exec(name);
    if (!match) continue;
    const start = local + 30 + view.getUint16(local + 26, true) +
      view.getUint16(local + 28, true);
    const data = bytes.subarray(start, start + packed);
    const icon = method === 8 ? await inflate(data) : data;
    if ((method === 0 || method === 8) && validSvg(icon)) {
      icons.set(KINDS[match[1]], icon);
    }
  }
  if (icons.size !== Object.keys(KINDS).length) {
    throw new Error("reaction_icons_missing");
  }
  return icons;
}

async function download(get: typeof fetch): Promise<Uint8Array> {
  const response = await get(PACKAGE, { signal: AbortSignal.timeout(120_000) });
  if (!response.ok || !response.body) {
    await response.body?.cancel();
    throw new Error("reaction_icons_unavailable");
  }
  const chunks: Uint8Array[] = [];
  let length = 0;
  for await (const chunk of response.body) {
    length += chunk.length;
    if (length > MAX_PACKAGE) throw new Error("reaction_icons_too_large");
    chunks.push(chunk);
  }
  return new Uint8Array(
    await new Blob(chunks.map((c) => c.slice())).arrayBuffer(),
  );
}

/** Paths of the cached icons; downloads them only when one is missing. */
export async function loadStandardIcons(
  directory: string,
  get: typeof fetch = fetch,
): Promise<StandardIcons> {
  const paths: StandardIcons = Object.fromEntries(
    Object.values(KINDS).map((
      kind,
    ) => [kind, join(directory, `reaction-${kind.toLowerCase()}.svg`)]),
  );
  try {
    for (const path of Object.values(paths)) {
      if (!validSvg(await Deno.readFile(path))) throw new Error("invalid");
    }
    return paths;
  } catch { /* Not cached yet. */ }
  const icons = await extractIcons(await download(get));
  await ensurePrivateDir(directory);
  for (const [kind, bytes] of icons) {
    const temporary = `${paths[kind]}.${Deno.pid}.tmp`;
    await Deno.writeFile(temporary, bytes, { mode: 0o600 });
    await Deno.rename(temporary, paths[kind]);
  }
  return paths;
}
