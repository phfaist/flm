// The histories of the places of the output views whose links lead to other places of the
// output: the PDF view (places in its pages, `views/pdf-links.ts`) and the HTML page in the
// frame (places in the page, `shared/page-links.ts`), one history of each kind of view for
// each document. Before each jump by a link, the reading position is recorded in place of the
// place shown, and the place of the link follows it; Back and Forward go along the places
// recorded, as a browser's history does (`state/history.ts`). The histories are kept here, by
// the document's path, so that they stay through builds and while the view is not shown, and
// in the window's session storage, so that they stay when the tools page is loaded again in
// the same tab; a stored history that cannot be read is left out. They hold places, not
// levels of the zoom. Back and Forward run on the output view shown (`useViewHistory`): from
// the PDF view's buttons, from the keys Alt+Left and Alt+Right and the mouse's back and
// forward buttons, whose own step in the browser's history is prevented, also when the page
// in the frame forwards them, and from the commands `back` and `forward` that a program's menu
// sends. The browser's own history is not used: the frame's pages share it, and the
// program's windows have none.

import type { Signal } from '@preact/signals';
import { signal } from '@preact/signals';
import { useLayoutEffect } from 'preact/hooks';
import type { HistoryStep } from '../shared/history';
import { historyButton, historyKey, takesText } from '../shared/history';
import type { PagePlace } from '../shared/page-links';
import { isPagePlace } from '../shared/page-links';
import type { History } from './state/history';
import { NO_HISTORY, canStep, current, jump, readHistory, stepped } from './state/history';
import { preview } from './state/store';
import type { Place } from './views/pdf-links';
import { isPlace } from './views/pdf-links';

/** The kinds of output view that keep a history of places: the PDF view, and the HTML page in the frame. */
export type ViewKind = 'pdf' | 'html';

/** The places of each kind of view. */
export interface ViewPlaces {
  pdf: Place;
  html: PagePlace;
}

/** Of each kind of view, the check of a place read from the session storage. */
const IS_PLACE: { [K in ViewKind]: (value: unknown) => value is ViewPlaces[K] } = { pdf: isPlace, html: isPagePlace };

/** The key of the history of the view `kind` of the document at `path` in the window's session storage. */
function storedKey(kind: ViewKind, path: string): string {
  return `flm-preview-${kind}-history:${path}`;
}

/** What a history is stored in: the window's session storage, or a stand-in for it. */
export type HistoryStorage = Pick<Storage, 'getItem' | 'setItem'>;

/**
 * The histories of the places of each kind of view, by the path of their document, each read
 * from the storage when first used and written into it at each change. A storage that fails
 * leaves each history in memory alone.
 */
export class ViewHistories {
  private readonly storage: () => HistoryStorage;
  private readonly histories = new Map<string, Signal<History<unknown>>>();

  /** `storage` gives the storage, at each use. */
  constructor(storage: () => HistoryStorage) {
    this.storage = storage;
  }

  /** The history of the view `kind` of the document at `path`, as a signal. */
  private signalOf<K extends ViewKind>(kind: K, path: string): Signal<History<ViewPlaces[K]>> {
    const key = storedKey(kind, path);
    let history = this.histories.get(key);
    if (history === undefined) {
      let stored: string | null = null;
      try {
        stored = this.storage().getItem(key);
      } catch {
        // A window whose storage is not available keeps the history only while it is open.
      }
      history = signal(readHistory(stored, IS_PLACE[kind]) ?? NO_HISTORY);
      this.histories.set(key, history);
    }
    return history as Signal<History<ViewPlaces[K]>>;
  }

  /** Makes `history` the history of the view `kind` of the document at `path`, and stores it. */
  private set<K extends ViewKind>(kind: K, path: string, history: History<ViewPlaces[K]>): void {
    this.signalOf(kind, path).value = history;
    try {
      this.storage().setItem(storedKey(kind, path), JSON.stringify(history));
    } catch {
      // A window whose storage is not available keeps the history only while it is open.
    }
  }

  /** The history of the view `kind` of the document at `path`; a component that reads it follows its changes. */
  of<K extends ViewKind>(kind: K, path: string): History<ViewPlaces[K]> {
    return this.signalOf(kind, path).value;
  }

  /** Records, in the history of the view `kind` of the document at `path`, a jump by a link from the place `from`, the reading position, to the place `to`. */
  jump<K extends ViewKind>(kind: K, path: string, from: ViewPlaces[K], to: ViewPlaces[K]): void {
    this.set(kind, path, jump(this.signalOf(kind, path).peek(), from, to));
  }

  /** Takes the step `step` in the history of the view `kind` of the document at `path`: the place to go to, or `null` when there is none. */
  step<K extends ViewKind>(kind: K, path: string, step: HistoryStep): ViewPlaces[K] | null {
    const history = this.signalOf(kind, path).peek();
    if (!canStep(history, step)) return null;
    const after = stepped(history, step);
    this.set(kind, path, after);
    return current(after);
  }
}

/** The histories of the tools page, in the window's session storage. */
const histories = new ViewHistories(() => window.sessionStorage);

/** The path of the document shown, `''` before the server names it. */
function documentPath(): string {
  return preview.peek().document ?? '';
}

/** The history of the places of the view `kind`, for the document shown. */
export function viewHistory<K extends ViewKind>(kind: K): History<ViewPlaces[K]> {
  return histories.of(kind, preview.value.document ?? '');
}

/** Records, in the history of the view `kind` of the document shown, a jump by a link from the place `from`, the reading position, to the place `to`. */
export function recordJump<K extends ViewKind>(kind: K, from: ViewPlaces[K], to: ViewPlaces[K]): void {
  histories.jump(kind, documentPath(), from, to);
}

/** Takes the step `step` in the history of the view `kind` of the document shown: the place to go to, or `null` when there is none. */
export function stepViewHistory<K extends ViewKind>(kind: K, step: HistoryStep): ViewPlaces[K] | null {
  return histories.step(kind, documentPath(), step);
}

/** The function that takes a step of the history on the view shown, or `null` while no view with a history is shown. */
const shownHistory = signal<((step: HistoryStep) => void) | null>(null);

/** Makes `run` the function that takes a step of the history while the calling view is mounted; `run` must stay the same function. */
export function useViewHistory(run: (step: HistoryStep) => void): void {
  useLayoutEffect(() => {
    shownHistory.value = run;
    return () => {
      if (shownHistory.peek() === run) shownHistory.value = null;
    };
  }, [run]);
}

/** Takes the step `step` on the view shown; nothing while no view with a history is shown. */
export function historyShown(step: HistoryStep): void {
  shownHistory.peek()?.(step);
}

/**
 * Takes the keys that step the history (`historyKey`), pressed in the tools page while a view
 * with a history is shown, outside a field of text: each takes its step, and the browser
 * takes no step of its own history.
 */
export function takeHistoryKeys(): void {
  window.addEventListener('keydown', (event) => {
    const step = historyKey(event);
    const run = shownHistory.peek();
    if (step === null || run === null || takesText(event.target)) return;
    event.preventDefault();
    run(step);
  }, true);
}

/**
 * Takes the mouse's back and forward buttons (`historyButton`) while a view with a history is
 * shown: the release of each takes its step, and the browser takes no step of its own
 * history, where it lets a page prevent it.
 */
export function takeHistoryButtons(): void {
  const pressed = (event: MouseEvent) => {
    const step = historyButton(event.button);
    const run = shownHistory.peek();
    if (step === null || run === null) return;
    event.preventDefault();
    if (event.type === 'mouseup') run(step);
  };
  window.addEventListener('mousedown', pressed, true);
  window.addEventListener('mouseup', pressed, true);
}
