// A history of the places shown, as a browser keeps one for a tab: the places in order and
// the one shown, Back and Forward along them, and a place shown after going back dropping the
// places after the one shown. The help keeps one of its pages and searches (`help.ts`); the
// PDF view and the HTML page in the frame keep one each of the places that their links left
// (`../view-history.ts`), where the reader scrolls away from the place shown, so that a jump
// records the place it leaves in its stead. Plain values and functions, so that the tests
// can run each case.

import type { HistoryStep } from '../../shared/history';

/** The places shown, in order, and the one shown now (`at`, `-1` before the first). */
export interface History<T> {
  visits: readonly T[];
  at: number;
}

export const NO_HISTORY: History<never> = { visits: [], at: -1 };

/** The place shown, or `null` before the first. */
export function current<T>(history: History<T>): T | null {
  return history.visits[history.at] ?? null;
}

/**
 * The history once the place `next` is shown: the places after the one shown are dropped,
 * and `next` follows it, unless it is the same place as the one shown (`same`).
 */
export function visit<T>(history: History<T>, next: T, same: (a: T, b: T) => boolean): History<T> {
  const shown = current(history);
  if (shown !== null && same(shown, next)) return history;
  const visits = [...history.visits.slice(0, history.at + 1), next];
  return { visits, at: visits.length - 1 };
}

export function canGoBack(history: History<unknown>): boolean {
  return history.at > 0;
}

export function canGoForward(history: History<unknown>): boolean {
  return history.at < history.visits.length - 1;
}

/** The history with `place` as the place shown: in place of the one shown, or as the first place before the first. */
function replaceShown<T>(history: History<T>, place: T): History<T> {
  if (history.at < 0) return { visits: [place], at: 0 };
  const visits = [...history.visits];
  visits[history.at] = place;
  return { visits, at: history.at };
}

/**
 * The history once a jump from the place `from` to the place `to` is made: `from` takes the
 * place of the one shown, the places after it are dropped, and `to` follows it.
 */
export function jump<T>(history: History<T>, from: T, to: T): History<T> {
  // Every jump is recorded, even one to the place it leaves.
  return visit(replaceShown(history, from), to, () => false);
}

/** Whether the history has a place to go to by the step `step`. */
export function canStep(history: History<unknown>, step: HistoryStep): boolean {
  return step === 'back' ? canGoBack(history) : canGoForward(history);
}

/** The history once the step `step` is taken: Back, to the place before the one shown, or Forward, to the place after it. */
export function stepped<T>(history: History<T>, step: HistoryStep): History<T> {
  if (!canStep(history, step)) return history;
  return { ...history, at: history.at + (step === 'back' ? -1 : 1) };
}

/**
 * The history that `text`, a history written as JSON (`JSON.stringify`), holds, each place
 * checked by `isPlace`; `null` for none, or for a text that holds no such history.
 */
export function readHistory<T>(text: string | null, isPlace: (value: unknown) => value is T): History<T> | null {
  if (text === null) return null;
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof value !== 'object' || value === null) return null;
  const { visits, at } = value as Record<string, unknown>;
  if (!Array.isArray(visits) || !visits.every(isPlace) || typeof at !== 'number' || !Number.isInteger(at)) return null;
  const fits = visits.length === 0 ? at === -1 : at >= 0 && at < visits.length;
  return fits ? { visits, at } : null;
}
