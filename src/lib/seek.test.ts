import { expect, it } from "vitest";
import { afterSeek, seekTarget } from "./seek";

const song = { app: "Player", artist: "Band", title: "Track", album: "", art: null, can_seek: true, duration_s: 120.5, position_s: 60, at_ms: 1000, playing: true };

it("keeps jumps between the start and the exact end", () => {
  expect([-5, 12.5, 130].map((n) => seekTarget(song, n))).toEqual([0, 12.5, 120.5]);
});

it("leaves the bar alone for live or unsupported players", () => {
  for (const change of [{ can_seek: false }, { can_seek: undefined }, { duration_s: null }, { duration_s: 0 }, { position_s: null }]) {
    expect(seekTarget({ ...song, ...change }, 30)).toBeNull();
  }
});

it("keeps the new position through late readings and follows the next song", () => {
  const old = { ...song, position_s: 10, at_ms: 500 };
  expect(afterSeek(song, old, 1000, 5000)).toBe(song);
  expect(afterSeek(song, { ...old, at_ms: 1900 }, 1000, 2000).position_s).toBe(61);
  // Moved in the player itself right after: read again later, that counts.
  expect(afterSeek(song, { ...old, at_ms: 1900 }, 1000, 4100).position_s).toBe(10);
  const next = { ...old, title: "Next" };
  expect(afterSeek(song, next, 1000, 2000)).toBe(next);
});
