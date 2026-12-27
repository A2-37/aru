import { describe, expect, it } from "vitest";
import { REPO_URL, SHARE_POST, SHARE_TO, STAR_DONE, STAR_SINCE, starStep } from "./star";

const DAY = 86_400_000;
const NOW = 1_800_000_000_000;

describe("starStep", () => {
  it("starts counting on the first look, and when the saved time makes no sense", () => {
    expect(starStep({}, NOW)).toBe("start");
    expect(starStep({ [STAR_SINCE]: "soon" }, NOW)).toBe("start");
    expect(starStep({ [STAR_SINCE]: String(NOW + DAY) }, NOW)).toBe("start");
  });

  it("asks only after three days", () => {
    expect(starStep({ [STAR_SINCE]: String(NOW - 3 * DAY + 1) }, NOW)).toBe("no");
    expect(starStep({ [STAR_SINCE]: String(NOW - 3 * DAY) }, NOW)).toBe("ask");
  });

  it("never asks again once answered", () => {
    expect(starStep({ [STAR_SINCE]: String(NOW - 90 * DAY), [STAR_DONE]: "1" }, NOW)).toBe("no");
  });
});

describe("share", () => {
  it("opens X and LinkedIn with the whole post in the box, link included", () => {
    expect(SHARE_POST).toContain(REPO_URL);
    for (const url of Object.values(SHARE_TO)) expect(new URL(url).searchParams.get("text")).toBe(SHARE_POST);
    expect(SHARE_POST.length).toBeLessThan(200);
  });
});
