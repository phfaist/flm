// The parts of the history of the places of an output view that the tools page and the page
// script share: the steps along a history, and the keys and the mouse's buttons that take
// them.

/** A step along a history. */
export type HistoryStep = 'back' | 'forward';

/** The fields of a key event that tell whether it is a key that steps a history. */
export type HistoryKeyEvent = Pick<KeyboardEvent, 'key' | 'altKey' | 'ctrlKey' | 'metaKey' | 'shiftKey'>;

/**
 * The step of the key pressed in `event`, or `null` when it is not a key that steps a
 * history: Alt with the left arrow (Back) or the right arrow (Forward), without Ctrl, Cmd or
 * Shift.
 */
export function historyKey(event: HistoryKeyEvent): HistoryStep | null {
  if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return null;
  switch (event.key) {
    case 'ArrowLeft':
      return 'back';
    case 'ArrowRight':
      return 'forward';
    default:
      return null;
  }
}

/**
 * The step of the mouse's button `button`, as a mouse event's `button` gives it, or `null`
 * when it is not a button that steps a history: the back button (3) and the forward
 * button (4).
 */
export function historyButton(button: number): HistoryStep | null {
  switch (button) {
    case 3:
      return 'back';
    case 4:
      return 'forward';
    default:
      return null;
  }
}

/**
 * Whether `target`, the target of a key event, takes text: a key that steps a history is the
 * field's there, so that Alt with an arrow keeps its own meaning in it (on macOS, Option with
 * an arrow moves by words).
 */
export function takesText(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable || target instanceof HTMLTextAreaElement) return true;
  // An input whose text can be selected: a field of text, not a checkbox or a button.
  return target instanceof HTMLInputElement && target.selectionStart !== null;
}
