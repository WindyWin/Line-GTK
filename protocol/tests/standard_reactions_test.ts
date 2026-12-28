import { assertEquals, assertRejects } from "@std/assert";
import { loadStandardIcons } from "../src/standard_reactions.ts";

/** A CRX-like file: junk header, then a ZIP with stored entries. */
function crx(names: string[], body = "<svg></svg>"): Uint8Array {
  const text = new TextEncoder();
  const data = text.encode(body);
  const local: number[] = [], central: number[] = [];
  const u16 = (n: number) => [n & 255, (n >> 8) & 255];
  const u32 = (n: number) => [...u16(n), ...u16(n >>> 16)];
  for (const name of names) {
    const n = text.encode(name);
    central.push(
      ...u32(0x02014b50),
      ...new Array(16).fill(0),
      ...u32(data.length),
      ...u32(data.length),
      ...u16(n.length),
      ...new Array(12).fill(0),
      ...u32(local.length),
      ...n,
    );
    local.push(
      ...u32(0x04034b50),
      ...new Array(22).fill(0),
      ...u16(n.length),
      ...u16(0),
      ...n,
      ...data,
    );
  }
  return new Uint8Array([
    ...text.encode("Cr24 header"),
    ...local,
    ...central,
    ...u32(0x06054b50),
    ...u32(0),
    ...u16(names.length),
    ...u16(names.length),
    ...u32(central.length),
    ...u32(local.length),
    ...u16(0),
  ]);
}

const all = [1, 2, 3, 4, 5, 6].map((i) =>
  `static/media/icon_100${i}_32x32.abc123.svg`
);
const serve = (bytes: Uint8Array, calls: { n: number }) =>
  (() => {
    calls.n++;
    return Promise.resolve(new Response(bytes.slice()));
  }) as typeof fetch;

Deno.test("standard reaction icons are downloaded once, then cached", async () => {
  const directory = await Deno.makeTempDir();
  const calls = { n: 0 };
  const get = serve(crx(all), calls);
  const first = await loadStandardIcons(directory, get);
  assertEquals(await loadStandardIcons(directory, get), first);
  assertEquals(calls.n, 1);
  assertEquals(Object.keys(first).length, 6);
  await Deno.remove(directory, { recursive: true });
});

Deno.test("a missing or unsafe icon caches nothing", async () => {
  const directory = await Deno.makeTempDir();
  for (
    const bytes of [
      crx(all.slice(1)),
      crx(all, "<svg><script></script></svg>"),
    ]
  ) {
    await assertRejects(() =>
      loadStandardIcons(directory, serve(bytes, { n: 0 }))
    );
  }
  assertEquals([...Deno.readDirSync(directory)], []);
  await Deno.remove(directory, { recursive: true });
});
