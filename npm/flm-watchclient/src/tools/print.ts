// Printing the output from the tools page. The print key (`printKey`) prints the output
// shown, not the tools page around it: the HTML page from its frame's window, whole (a
// call from the tools page keeps the author's gesture, and works with a page that lacks the
// page script); a PDF file alone in a new tab, where the browser's own viewer prints it; any
// other output, and the line shown without one, with the tools page, whose print stylesheet
// leaves out the controls and lets a text run over pages (`tools.css`). The browser's own
// command to print, from its menu, prints the tools page as it is.

import { printKey } from '../shared/print';
import { view } from './state/build';
import { preview } from './state/store';
import { printPage } from './views/channel';

/** Prints the output shown. */
function printShown(): void {
  switch (view(preview.peek()).kind) {
    case 'frame':
      printPage();
      break;
    case 'pdf':
      window.open('/', '_blank', 'noopener');
      break;
    default:
      window.print();
  }
}

/** Takes the print key pressed in the tools page: it prints the output shown, and the browser does not print the tools page. */
export function takePrintKey(): void {
  window.addEventListener('keydown', (event) => {
    if (!printKey(event)) return;
    event.preventDefault();
    printShown();
  }, true);
}
