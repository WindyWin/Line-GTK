/**
 * A shared location: LINE sends it as a LOCATION message with the place's
 * title, address and coordinates. The client shows it as a card with a map
 * link, and nothing is fetched until that link is clicked.
 *
 * Ported from ToRoPaPa/Line-GTK@944f611, which took it from
 * TangerineNightmare/line-gtk-super (based on yu88569/Line-yux@ee3aab1 and
 * @8209215).
 */
export type LocationInfo = {
  title: string;
  address: string;
  latitude: number;
  longitude: number;
};

/** LINE sends coordinates as numbers or, in E2EE payloads, decimal strings. */
function coordinate(value: unknown): number | null {
  if (typeof value === "number") return value;
  if (typeof value !== "string") return null;
  const decimal = value.trim();
  if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(decimal)) return null;
  return Number(decimal);
}

function trimmed(value: unknown): string {
  return typeof value === "string" ? value.trim() : "";
}

export function parseLocation(value: unknown): LocationInfo | null {
  if (!value || typeof value !== "object") return null;
  const raw = value as Record<string, unknown>;
  const latitude = coordinate(raw.latitude);
  const longitude = coordinate(raw.longitude);
  if (
    latitude === null || longitude === null ||
    !Number.isFinite(latitude) || !Number.isFinite(longitude) ||
    Math.abs(latitude) > 90 || Math.abs(longitude) > 180
  ) return null;
  return {
    title: trimmed(raw.title),
    address: trimmed(raw.address),
    latitude,
    longitude,
  };
}

/** The location a message carries, or null for any other kind of message. */
export function locationOf(
  contentType: string,
  location: unknown,
): LocationInfo | null {
  return contentType === "LOCATION" ? parseLocation(location) : null;
}
