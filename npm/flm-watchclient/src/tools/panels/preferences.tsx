// The Preferences page: the tools page at `/.flm-preview/preferences`, served by the server
// of the viewer settings alone, which shows the viewer settings apart from any document, as
// the Preferences window of a program shows them (`PROTOCOL.md`, "The Preferences page").
// It holds the rows of the Viewer tab alone, at the size of the controls.

import { useEffect } from 'preact/hooks';
import { ViewerTab } from './viewer';

export function Preferences() {
  useEffect(() => {
    document.title = 'FLM preferences';
  }, []);
  return (
    <div class="flm-preferences">
      <ViewerTab alone />
    </div>
  );
}
