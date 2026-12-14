// Edit: the status bar's button that opens the document's file at its first line in the
// editor of the viewer settings, as *Open in editor* of the Problems tab and of the Inspect
// card opens a place (`openPlace`); with no editor set, it opens the panel on the Viewer
// tab, where the editor is chosen, and says so in the status bar (`editAction`).

import { Icon } from './controls/icon';
import { openPlace } from './requests';
import { editAction } from './state/viewer';
import { dispatch, focusTab, preview, viewer } from './state/store';

/** What the status bar says after a click on Edit with no editor set. */
const NO_EDITOR = 'Missing editor: choose one under ‘Editor’ in the ‘Viewer’ tab';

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
      focusTab('viewer');
      dispatch({ type: 'noted', text: NO_EDITOR });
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
