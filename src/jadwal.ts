/**
 * Schedule times for the upload step. The user picks a date and a time in an Indonesian time
 * zone; YouTube gets `publishAt` in UTC. Indonesia has no daylight saving time, so each zone is
 * a fixed offset and no time zone library is needed. Keep in step with `TIME_ZONES` in upload.rs.
 */

export interface TimeZoneOption {
  id: string;
  label: string;
  /** Short name shown after a time, like "WIB". */
  short: string;
  offsetHours: number;
}

export const TIME_ZONES: TimeZoneOption[] = [
  { id: "Asia/Jakarta", label: "WIB (Jakarta, UTC+7)", short: "WIB", offsetHours: 7 },
  { id: "Asia/Makassar", label: "WITA (Makassar, UTC+8)", short: "WITA", offsetHours: 8 },
  { id: "Asia/Jayapura", label: "WIT (Jayapura, UTC+9)", short: "WIT", offsetHours: 9 },
];

export const DEFAULT_TIME_ZONE = TIME_ZONES[0].id;

export function zoneOf(id: string): TimeZoneOption {
  return TIME_ZONES.find((z) => z.id === id) ?? TIME_ZONES[0];
}

const p = (n: number) => String(n).padStart(2, "0");

/** UTC ISO string without milliseconds, as YouTube and upload.rs expect. */
export function isoUtc(ms: number): string {
  return new Date(ms).toISOString().replace(/\.\d{3}Z$/, "Z");
}

/** `{ date: "YYYY-MM-DD", time: "HH:MM" }` in the zone, from a UTC ISO string. */
export function toZoneParts(utc: string | null, zone: string): { date: string; time: string } {
  const ms = utc ? Date.parse(utc) : NaN;
  if (Number.isNaN(ms)) return { date: "", time: "" };
  // Shifting by the offset and reading the UTC fields gives the wall clock in that zone.
  const d = new Date(ms + zoneOf(zone).offsetHours * 3_600_000);
  return {
    date: `${d.getUTCFullYear()}-${p(d.getUTCMonth() + 1)}-${p(d.getUTCDate())}`,
    time: `${p(d.getUTCHours())}:${p(d.getUTCMinutes())}`,
  };
}

/** Unix milliseconds of a date and time in the zone, or null when either is missing or wrong. */
export function fromZoneParts(date: string, time: string, zone: string): number | null {
  const dm = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date);
  const tm = /^(\d{2}):(\d{2})(?::\d{2})?$/.exec(time);
  if (!dm || !tm) return null;
  const [y, mo, d] = [Number(dm[1]), Number(dm[2]), Number(dm[3])];
  const [h, mi] = [Number(tm[1]), Number(tm[2])];
  if (mo < 1 || mo > 12 || d < 1 || d > 31 || h > 23 || mi > 59) return null;
  const wall = Date.UTC(y, mo - 1, d, h, mi);
  // Date.UTC rolls 31 February over into March; refuse such dates.
  if (new Date(wall).getUTCDate() !== d) return null;
  return wall - zoneOf(zone).offsetHours * 3_600_000;
}

/** The first suggestion: the next whole hour that is at least an hour away. */
export function defaultPublishAt(nowMs: number): string {
  const hour = 3_600_000;
  return isoUtc(Math.ceil((nowMs + hour) / hour) * hour);
}

/** YouTube needs some lead time; upload.rs refuses anything under a minute away. */
export const MIN_LEAD_MS = 2 * 60_000;

const DAYS = ["Minggu", "Senin", "Selasa", "Rabu", "Kamis", "Jumat", "Sabtu"];
const MONTHS = [
  "Januari",
  "Februari",
  "Maret",
  "April",
  "Mei",
  "Juni",
  "Juli",
  "Agustus",
  "September",
  "Oktober",
  "November",
  "Desember",
];

/** "Sabtu, 20 Desember 2026 pukul 16.00 WIB". */
export function describe(utc: string, zone: string): string {
  const ms = Date.parse(utc);
  if (Number.isNaN(ms)) return "";
  const z = zoneOf(zone);
  const d = new Date(ms + z.offsetHours * 3_600_000);
  return `${DAYS[d.getUTCDay()]}, ${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()} pukul ${p(
    d.getUTCHours(),
  )}.${p(d.getUTCMinutes())} ${z.short}`;
}
