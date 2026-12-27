import type { CalEvent } from "./api";
import { dayLong, dayShort, startOfDay, time } from "./format";
import { editorTimes } from "./myevents";

/** Seconds between an event's start and end, exactly as the editor will save it. */
export function eventLength(date: string, from: string, to: string): number {
  const { start, end } = editorTimes({ date, endDate: "", from, to, allDay: false });
  return end - start;
}

/** Seconds as "45m", "1h" or "1h 30m". */
export function lengthText(secs: number): string {
  const mins = Math.round(secs / 60);
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return [h && `${h}h`, (m || !h) && `${m}m`].filter(Boolean).join(" ");
}

/** When an event is, in words: one day, several days, or past midnight. */
export function eventWhen(e: Pick<CalEvent, "start" | "end" | "all_day">): string {
  const start = e.start * 1000;
  const end = e.end * 1000;
  if (e.all_day) {
    // The end is the midnight after the last day.
    const last = Math.max(start, end - 1);
    return startOfDay(last) === startOfDay(start) ? dayLong(start) : `${dayShort(start)} – ${dayShort(last)}`;
  }
  // A reminder without an end.
  if (end <= start) return `${dayLong(start)} · ${time(start)}`;
  const length = lengthText(e.end - e.start);
  if (startOfDay(end) === startOfDay(start)) return `${dayLong(start)} · ${time(start)} – ${time(end)} · ${length}`;
  return `${dayShort(start)}, ${time(start)} – ${dayShort(end)}, ${time(end)} · ${length}`;
}
