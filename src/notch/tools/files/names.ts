/** Where a new name differs from the old one: [start, end) in `to`, after
 *  taking off what both start and end with. Empty when nothing was added. */
export function changedPart(from: string, to: string): [number, number] {
  const max = Math.min(from.length, to.length);
  let a = 0;
  while (a < max && from[a] === to[a]) a++;
  let tail = 0;
  while (tail < max - a && from[from.length - 1 - tail] === to[to.length - 1 - tail]) tail++;
  return [a, to.length - tail];
}

const two = (n: number) => String(n).padStart(2, "0");

/** A template's name with today's date in it, as file_templates.rs `fill`
 *  will write it ($USER stays: only the Rust side knows it). */
export function filledName(name: string, now = new Date()): string {
  const v: Record<string, string> = {
    $YYYY: String(now.getFullYear()),
    $YY: two(now.getFullYear() % 100),
    $MM: two(now.getMonth() + 1),
    $DD: two(now.getDate()),
    $hh: two(now.getHours()),
    $mm: two(now.getMinutes()),
    $ss: two(now.getSeconds()),
  };
  return name.replace(/\$(?:YYYY|YY|MM|DD|hh|mm|ss)/g, (k) => v[k]);
}

/** The entries of a PATH-like list that repeat an earlier one. Windows
 *  ignores capitals, spaces around it and either slash at the end; elsewhere
 *  (`unix`) only a / at the end means nothing. Blank entries don't count. */
export function repeats(parts: string[], unix = false): Set<number> {
  const seen = new Set<string>();
  const out = new Set<number>();
  parts.forEach((p, i) => {
    if (!p.trim()) return;
    const key = unix ? p.replace(/\/+$/, "") || "/" : p.trim().replace(/[\\/]+$/, "").toLowerCase();
    if (!key) return;
    if (seen.has(key)) out.add(i);
    seen.add(key);
  });
  return out;
}

/** The list without the blank rows left from "Add entry". On Linux and macOS
 *  an empty entry can mean something ("and the usual places" in MANPATH), so
 *  as many as the saved value had stay. */
export function withoutBlanks(value: string, saved: string, sep: string, unix: boolean): string {
  const parts = value.split(sep);
  const blank = (s: string) => !s.trim();
  let extra = parts.filter(blank).length - (unix && saved ? saved.split(sep).filter(blank).length : 0);
  // New rows are added at the end, so those go first.
  for (let i = parts.length - 1; i >= 0 && extra > 0; i--) if (blank(parts[i])) parts.splice(i, 1), extra--;
  return parts.join(sep);
}

/** How many lines someone changed, added or took out between two versions
 *  of a list. An edited line is one old line gone and one new: count it once. */
export function changeCount(before: string[], now: string[]): number {
  const left = new Map<string, number>();
  for (const l of before) left.set(l, (left.get(l) ?? 0) + 1);
  let added = 0;
  for (const l of now) {
    const n = left.get(l) ?? 0;
    if (n > 0) left.set(l, n - 1);
    else added++;
  }
  const gone = [...left.values()].reduce((a, b) => a + b, 0);
  return Math.max(added, gone);
}
