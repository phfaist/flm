// The key that prints the output, which the tools page and the page script share.

/** The fields of a key event that tell whether it is the print key. */
export type PrintKeyEvent = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

/**
 * Whether the key pressed in `event` is the print key: Ctrl or Cmd with P, without Shift or
 * Alt. The letter counts in either case, so that the key works with Caps Lock on.
 */
export function printKey(event: PrintKeyEvent): boolean {
  return (event.ctrlKey || event.metaKey) && !event.shiftKey && !event.altKey && (event.key === 'p' || event.key === 'P');
}
