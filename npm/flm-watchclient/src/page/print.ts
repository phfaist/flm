// The print key pressed in the page, while the page script takes the tools page's keys
// (`takesKeys`): the page prints itself, whole, where the browser would print the tools page
// around it, which shows one screen of the page.

import { printKey } from '../shared/print';
import { takesKeys } from './tools';

/** Takes the print key pressed in the page, while the page script takes the tools page's keys: the page prints itself. */
export function startPrintKey(): void {
  window.addEventListener('keydown', (event) => {
    if (!printKey(event) || !takesKeys()) return;
    event.preventDefault();
    window.print();
  }, true);
}
