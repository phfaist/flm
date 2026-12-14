// What the viewer settings drive in the tools page: the panel's side and sizes, a closed
// panel opened on the Problems tab after a build with an error (an open panel keeps the tab
// it shows), and what a click on the status bar's Edit does. Nothing here touches the page,
// so that the tests can run each case.

import type { OpenTarget, Problem } from '../../shared/protocol';
import type { Editor, ViewerSettings } from '../../shared/viewer';
import { counts } from './build';
import type { Side, Sizes } from './layout';
import { FIRST_SIZES } from './layout';

/** The panel's side and its sizes as the settings give them; a size not given is the first. */
export function layoutOf(settings: ViewerSettings): { side: Side; sizes: Sizes } {
  return {
    side: settings.panelSide,
    sizes: { right: settings.panelWidth ?? FIRST_SIZES.right, bottom: settings.panelHeight ?? FIRST_SIZES.bottom },
  };
}

/**
 * Whether a build whose problems are `problems` opens the panel on the Problems tab: only
 * when the setting asks for it, the panel is closed (`panelOpen` false) and the build has an
 * error. An open panel keeps the tab it shows, and the panel opens by itself in no other case.
 */
export function opensProblems(
  settings: ViewerSettings,
  panelOpen: boolean,
  problems: readonly Problem[],
): boolean {
  return settings.openProblemsOnErrors && !panelOpen && counts(problems).errors > 0;
}

/** The name of the editor command among the editors, which has no name of an editor of its own. */
export const CUSTOM = 'custom';

/**
 * What a click on the status bar's Edit does, with the button's title: open `target` in the
 * editor of the viewer settings, or, with no editor set, open the panel on the tab where
 * the editor is chosen.
 */
export type EditAction =
  | { kind: 'open'; target: OpenTarget; title: string }
  | { kind: 'choose'; title: string };

/**
 * What a click on Edit does for the document's file `document` (`hello.document`), by the
 * viewer settings `settings` and the editors the server knows, `editors`: with an editor
 * set, open the file at its first line, the title naming the editor when it has a name; with
 * none, choose an editor.
 */
export function editAction(settings: ViewerSettings, editors: readonly Editor[], document: string): EditAction {
  const name = settings.editor;
  if (name === null) return { kind: 'choose', title: 'Choose an editor in which to open the document' };
  const label = name === CUSTOM ? undefined : editors.find((editor) => editor.name === name)?.label;
  return {
    kind: 'open',
    target: { file: document, line: 1, column: 1 },
    title: label === undefined ? 'Open the document in the editor' : `Open the document in ${label}`,
  };
}
