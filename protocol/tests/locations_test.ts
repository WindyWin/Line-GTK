import { assertEquals } from "@std/assert";
import { locationOf, parseLocation } from "../src/locations.ts";

Deno.test("a location keeps its title, address and coordinates", () => {
  assertEquals(
    parseLocation({
      title: " Ben Thanh Market ",
      address: "Le Loi, District 1, Ho Chi Minh City",
      latitude: 10.772,
      longitude: 106.698,
    }),
    {
      title: "Ben Thanh Market",
      address: "Le Loi, District 1, Ho Chi Minh City",
      latitude: 10.772,
      longitude: 106.698,
    },
  );
});

Deno.test("E2EE payloads send coordinates as decimal strings", () => {
  assertEquals(
    parseLocation({ latitude: "35.6812", longitude: "-139.7671" }),
    { title: "", address: "", latitude: 35.6812, longitude: -139.7671 },
  );
});

Deno.test("broken or out of range coordinates give no location", () => {
  const broken: unknown[] = [
    null,
    "Tokyo",
    {},
    { latitude: 10 },
    { latitude: "10;rm", longitude: "106" },
    { latitude: "", longitude: "106" },
    { latitude: 91, longitude: 0 },
    { latitude: 0, longitude: -180.5 },
    { latitude: Number.NaN, longitude: 0 },
    { latitude: "1e3", longitude: "0" },
  ];
  for (const value of broken) {
    assertEquals(parseLocation(value), null, JSON.stringify(value));
  }
});

Deno.test("only LOCATION messages carry a location", () => {
  const place = { latitude: 1, longitude: 2 };
  assertEquals(locationOf("NONE", place), null);
  assertEquals(locationOf("LOCATION", place)?.longitude, 2);
  assertEquals(locationOf("LOCATION", undefined), null);
});
