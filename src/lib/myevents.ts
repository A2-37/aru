/** Helpers for the user's own calendar events (My events). */
import { addDays } from "./format";
import { MY_EVENTS, type CalEvent } from "./api";

/** The database id of one of the user's own events, from its CalEvent id. */
export function myEventId(e: Pick<CalEvent, "account" | "id">): number | null {
  if (e.account !== MY_EVENTS) return null;
  const m = /^local:(\d+)@/.exec(e.id);
  return m ? Number(m[1]) : null;
}

const pad = (n: number) => String(n).padStart(2, "0");
/** "YYYY-MM-DD" and "HH:MM" in local time, for date and time inputs. */
export function toInputs(secs: number) {
  const d = new Date(secs * 1000);
  return { date: `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`, time: `${pad(d.getHours())}:${pad(d.getMinutes())}` };
}
/** Local date + time inputs back to unix secs (NaN if either is blank). */
export function fromInputs(date: string, t: string) {
  const [y, m, d] = date.split("-").map(Number);
  const [hh, mm] = (t || "00:00").split(":").map(Number);
  if (!y || !m || !d || Number.isNaN(hh) || Number.isNaN(mm)) return NaN;
  // Feb 30 would roll over into another month: reject it. (Checked on the
  // midnight of the day, so a DST gap at midnight cannot change the day.)
  const day = new Date(y, m - 1, d);
  if (day.getFullYear() !== y || day.getMonth() !== m - 1 || day.getDate() !== d) return NaN;
  // 99:99 would roll over into another time; 24:00 stays the next midnight, as before.
  if (hh < 0 || mm < 0 || hh > 24 || mm > 59 || (hh === 24 && mm > 0)) return NaN;
  return Math.floor(new Date(y, m - 1, d, hh, mm).getTime() / 1000);
}

/** The times typed that never come on their day, because the clocks go
 *  forward past them (2:30 AM on the night of the change). */
export function skippedTime(secs: number, t: string): boolean {
  const [hh, mm] = t.split(":").map(Number);
  const d = new Date(secs * 1000);
  return d.getHours() !== hh % 24 || d.getMinutes() !== mm;
}

/** The last day the editor starts with. An all-day event's end is the midnight
 *  after it. Any other event counts as on the day it starts, so turning on
 *  "All day" for one from 11 PM to midnight doesn't make it two days. */
export function lastDayOf(e: { start: number; end: number; all_day: boolean }): string {
  return toInputs(e.all_day ? addDays(e.end * 1000, -1) / 1000 : e.start).date;
}

const dayMs = (v: string) => (/^\d{4}-\d\d-\d\d$/.test(v) ? Date.parse(v) : NaN);

/** How many days the last day is after the first; 0 when it's before, or either is half typed. */
export function daysAfter(first: string, last: string): number {
  return Math.max(0, Math.round((dayMs(last) - dayMs(first)) / 86_400_000)) || 0;
}

/** The date this many days later, or "" when there's none to give. */
export function dayPlus(date: string, days: number): string {
  const d = new Date(dayMs(date) + days * 86_400_000);
  return Number.isNaN(d.getTime()) || d.getUTCFullYear() > 9999 ? "" : d.toISOString().slice(0, 10);
}

/** Start/end secs from the editor fields. A timed event that ends at or
 *  before its start time runs past midnight; all-day events end the
 *  midnight after their last day. NaN for a time that can't be: blank, or
 *  one the clocks skip that day. */
export function editorTimes(f: { date: string; endDate: string; from: string; to: string; allDay: boolean }): { start: number; end: number } {
  if (f.allDay) {
    const start = fromInputs(f.date, "00:00");
    const last = fromInputs(f.endDate || f.date, "00:00");
    const [y, m, d] = (f.endDate && last >= start ? f.endDate : f.date).split("-").map(Number);
    const end = Math.floor(new Date(y, m - 1, d + 1).getTime() / 1000);
    return { start, end };
  }
  let start = fromInputs(f.date, f.from);
  if (skippedTime(start, f.from)) start = NaN;
  let end = fromInputs(f.date, f.to);
  if (end <= start) {
    const [y, m, d] = f.date.split("-").map(Number);
    const [hh, mm] = f.to.split(":").map(Number);
    end = Math.floor(new Date(y, m - 1, d + 1, hh, mm).getTime() / 1000);
  }
  if (skippedTime(end, f.to)) end = NaN;
  return { start, end };
}

