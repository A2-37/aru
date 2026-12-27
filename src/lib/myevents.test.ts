import { describe, expect, it } from "vitest";
import { dayPlus, daysAfter, editorTimes, fromInputs, lastDayOf, myEventId, toInputs } from "./myevents";

const at = (y: number, m: number, d: number, h = 0, min = 0) => Math.floor(new Date(y, m - 1, d, h, min).getTime() / 1000);

describe("my events", () => {
  it("reads the saved id only from Aru's own events", () => {
    expect(myEventId({ account: "local", id: "local:42@1765000000" })).toBe(42);
    expect(myEventId({ account: "a@b.com", id: "local:42@1" })).toBeNull();
    expect(myEventId({ account: "local", id: "weird" })).toBeNull();
  });

  it("round-trips date and time inputs in local time", () => {
    const s = at(2026, 12, 11, 16, 0);
    expect(toInputs(s)).toEqual({ date: "2026-12-11", time: "16:00" });
    expect(fromInputs("2026-12-11", "16:00")).toBe(s);
    expect(fromInputs("", "16:00")).toBeNaN();
  });

  it("rejects dates and times that roll over, and a blank end time", () => {
    expect(fromInputs("2026-02-30", "10:00")).toBeNaN();
    expect(fromInputs("2026-12-11", "99:99")).toBeNaN();
    // A blank end time stays NaN so the editor shows "Pick a date and time." instead of saving a 14-hour event.
    expect(editorTimes({ date: "2026-12-11", endDate: "", from: "10:00", to: "", allDay: false }).end).toBeNaN();
    // 24:00 keeps its old meaning: the next day's midnight.
    expect(fromInputs("2026-12-11", "24:00")).toBe(at(2026, 12, 12, 0));
  });

  it("a 4 to 5 pm meeting", () => {
    expect(editorTimes({ date: "2026-12-11", endDate: "", from: "16:00", to: "17:00", allDay: false })).toEqual({ start: at(2026, 12, 11, 16), end: at(2026, 12, 11, 17) });
  });

  it("an end before the start runs past midnight", () => {
    expect(editorTimes({ date: "2026-12-11", endDate: "", from: "23:00", to: "01:00", allDay: false })).toEqual({ start: at(2026, 12, 11, 23), end: at(2026, 12, 12, 1) });
  });

  it("all-day events end the midnight after their last day", () => {
    expect(editorTimes({ date: "2026-12-11", endDate: "2026-12-11", from: "", to: "", allDay: true })).toEqual({ start: at(2026, 12, 11), end: at(2026, 12, 12) });
    expect(editorTimes({ date: "2026-12-30", endDate: "2027-01-02", from: "", to: "", allDay: true })).toEqual({ start: at(2026, 12, 30), end: at(2027, 1, 3) });
    // A last day before the first is ignored.
    expect(editorTimes({ date: "2026-12-11", endDate: "2026-12-01", from: "", to: "", allDay: true })).toEqual({ start: at(2026, 12, 11), end: at(2026, 12, 12) });
  });
});

const inZone = (tz: string, f: () => void) => {
  const was = process.env.TZ;
  process.env.TZ = tz;
  try {
    f();
  } finally {
    if (was === undefined) delete process.env.TZ;
    else process.env.TZ = was;
  }
};

describe("the night the clocks go forward", () => {
  const day = { date: "2024-03-10", endDate: "", allDay: false };
  it("refuses a time that never comes, instead of saving a day-long event", () => {
    inZone("America/New_York", () => {
      expect(editorTimes({ ...day, from: "02:30", to: "03:15" }).start).toBeNaN();
      expect(editorTimes({ ...day, from: "01:00", to: "02:30" }).end).toBeNaN();
      const { start, end } = editorTimes({ ...day, from: "01:30", to: "03:15" });
      expect(end - start).toBe(45 * 60);
    });
  });
});

describe("moving an all-day event", () => {
  it("counts the days between, and gives the same number back elsewhere", () => {
    expect(daysAfter("2026-12-30", "2027-01-01")).toBe(2);
    expect(dayPlus("2028-02-28", 2)).toBe("2028-03-01");
    expect(dayPlus("1998-12-27", 0)).toBe("1998-12-27");
  });
  it("starts from the day the event starts on, also late in the evening", () => {
    const at = (d: number, h: number) => new Date(2026, 11, d, h).getTime() / 1000;
    expect(lastDayOf({ start: at(27, 23), end: at(28, 0), all_day: false })).toBe("2026-12-27");
    expect(lastDayOf({ start: at(27, 0), end: at(28, 0), all_day: true })).toBe("2026-12-27");
    expect(lastDayOf({ start: at(27, 0), end: at(30, 0), all_day: true })).toBe("2026-12-29");
  });
  it("copes with a last day before the first, half-typed dates and silly years", () => {
    expect(daysAfter("2026-12-27", "2026-12-01")).toBe(0);
    expect(daysAfter("", "2026-12-01")).toBe(0);
    expect(dayPlus("", 1)).toBe("");
    expect(dayPlus("31998-12-27", 0)).toBe("");
    expect(dayPlus("9999-12-31", 1)).toBe("");
  });
});
