// The live preview's page script: it keeps the document's page in step with the document
// while `flm watch` runs, marks the elements the last build's problems lie in, opens a
// clicked element's place in the editor, and exchanges messages with the tools page when
// the page is shown in its frame, where it follows the links within the page itself and
// opens the links to other pages in a new tab (`history.ts`). It adds no visible element to
// the page, defines no global name and changes no built-in object. `PROTOCOL.md` specifies
// what it expects of the page and of the server.
//
// A page that no server serves, such as a file that `flm watch -o` wrote opened from disk,
// has no server to listen to and no editor to ask: there the page script starts nothing,
// and the page shows the document alone. A page in the tools page's frame takes the level of
// the zoom it last had there before it is first drawn (`zoom.ts`).

import { start } from './connection';
import { restoreZoom } from './zoom';

/** Whether the page was served over HTTP, as the preview's server serves it. */
const served = window.location.protocol === 'http:' || window.location.protocol === 'https:';

if (served) {
  restoreZoom();
  if (document.body === null) {
    document.addEventListener('DOMContentLoaded', start);
  } else {
    start();
  }
}
