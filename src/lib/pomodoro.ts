/** The Pomodoro's lengths, in whole minutes. Rust reads the same settings,
 *  with the same limits, when a block starts (Pomodoro in timers.rs). */
export const POMODORO = {
  focus: { key: "pomodoro.focus", usual: 25, max: 180 },
  break: { key: "pomodoro.break", usual: 5, max: 60 },
} as const;

/** A typed or saved length, or null when it isn't one Aru can use. */
export function minutesOf(kind: keyof typeof POMODORO, text: string | undefined): number | null {
  const v = (text ?? "").trim();
  const m = Number(v);
  return /^\d+$/.test(v) && m >= 1 && m <= POMODORO[kind].max ? m : null;
}
