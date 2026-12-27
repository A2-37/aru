import { describe, expect, it } from "vitest";
import { minutesOf } from "./pomodoro";

describe("minutesOf", () => {
  it("takes whole minutes within the limits, and nothing else", () => {
    expect(minutesOf("focus", "50")).toBe(50);
    expect(minutesOf("focus", " 180 ")).toBe(180);
    expect(minutesOf("break", "60")).toBe(60);
    for (const bad of [undefined, "", "0", "-5", "2.5", "1e2", "181", "abc"]) expect(minutesOf("focus", bad)).toBeNull();
    expect(minutesOf("break", "61")).toBeNull();
  });
});
