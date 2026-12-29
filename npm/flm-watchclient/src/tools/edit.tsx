// Edit: the status bar's button that opens the document's file at its first line in the
// editor of the viewer settings, as *Open in editor* of the Problems tab and of the Inspect
// card opens a place (`openPlace`). With no editor set (`editAction`), it shows where the
// editor is chosen, and says so in the status bar: the panel's Viewer tab, or in the window
// of a program (`IN_APP`), which offers no Viewer tab, the program's Preferences window,
// which the program shows when the page opens the Preferences page.

import { PREFERENCES } from '../shared/viewer';
import { Icon } from './controls/icon';
import { IN_APP } from './host';
import { openPlace } from './requests';
import { editAction } from './state/viewer';
import { dispatch, focusTab, preview, viewer } from './state/store';

/** What the status bar says after a click on Edit with no editor set. */
const NO_EDITOR = 'Missing editor: choose one under ‘Editor’ in the ‘Viewer’ tab';

/**
 * The same, in the window of a program: its Preferences window is named so on Linux and
 * Windows, and Settings on macOS, which the page cannot tell apart.
 */
const NO_EDITOR_IN_APP = 'Missing editor: choose one under ‘Editor’ in ‘Preferences’ (‘Settings’ on macOS)';

/** Shows where the editor is chosen, and says so in the status bar. */
function chooseEditor(): void {
  if (IN_APP) {
    window.open(PREFERENCES);
    dispatch({ type: 'noted', text: NO_EDITOR_IN_APP });
  } else {
    focusTab('viewer');
    dispatch({ type: 'noted', text: NO_EDITOR });
  }
}

/** The status bar's Edit; nothing before the server names the document. */
export function EditButton() {
  const document = preview.value.document;
  if (document === null) return null;
  const { settings, editors } = viewer.value;
  const action = editAction(settings, editors, document);
  const click = () => {
    if (action.kind === 'open') {
      void openPlace(action.target);
    } else {
      chooseEditor();
    }
  };
  return (
    <button
      type="button"
      class="flm-edit"
      title={action.title}
      disabled={preview.value.connection === 'disconnected'}
      onClick={click}
    >
      <Icon name="square-pen" size={14} />
      <span class="flm-words">Edit</span>
    </button>
  );
}
