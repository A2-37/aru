import type { NowPlaying } from "./api";
import { livePosition } from "./lyrics";

export const trackKey = (m: NowPlaying) => [m.app, m.title, m.artist, m.album].join("\u001f");

export function seekTarget(m: NowPlaying, seconds: number): number | null {
  const end = m.duration_s ?? 0;
  if (!m.can_seek || !Number.isFinite(m.position_s) || !Number.isFinite(end) || end <= 0 || !Number.isFinite(seconds)) return null;
  return Math.min(end, Math.max(0, seconds));
}

/** How long after a jump a reading elsewhere is taken for a late one. */
export const SEEK_SETTLES_MS = 3000;

// A poll already in flight or a cached player report can still describe the old position.
export function afterSeek(current: NowPlaying, report: NowPlaying, requested: number, now: number): NowPlaying {
  if (trackKey(report) !== trackKey(current) || !report.can_seek) return report;
  if (report.at_ms != null && report.at_ms < requested) return current;
  const expected = livePosition(current, now);
  const actual = livePosition(report, now);
  if (now - requested < SEEK_SETTLES_MS && expected != null && actual != null && Math.abs(actual - expected) > 0.5) {
    return { ...report, position_s: expected, at_ms: now };
  }
  return report;
}
