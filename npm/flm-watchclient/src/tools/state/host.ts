// What the tools page makes of the program it is shown in (`PROTOCOL.md`, "In the window of
// a program"): the marker `app` in the query of its address, and the commands that the
// program's menu sends by the DOM event `COMMAND_EVENT`. Nothing here reads the page's
// address or listens for an event (`../host.ts`), so that the tests can run each case.

import type { ZoomAction } from '../../shared/zoom';
import type { HistoryStep } from '../../shared/history';

/** The name of the DOM event by which a program sends a command to the tools page. */
export const COMMAND_EVENT = 'flm-preview-command';

/**
 * Whether the query `search` of the tools page's address, as `location.search` gives it,
 * holds the marker `app`: the page is shown in a window of a program whose own menu
 * carries the tools page's commands and their keys.
 */
export function marksApp(search: string): boolean {
  return new URLSearchParams(search).has('app');
}

/**
 * What the commands act on: the level of the zoom of the view shown, a history (that of the
 * PDF view shown, or that of the help browser alone), and the panel.
 */
export interface CommandTargets {
  /** Runs a command on the level of the zoom of the view shown. */
  zoom: (action: ZoomAction) => void;
  /** Takes a step of the history: of the places of the PDF view shown, or of the pages of the help browser alone. */
  history: (step: HistoryStep) => void;
  /** Opens the panel on the Export tab, with the focus in it. */
  showExport: () => void;
}

/**
 * Carries out the command that `detail`, the detail of a `COMMAND_EVENT`, names, on
 * `targets`. A detail that names no command does nothing.
 */
export function runCommand(detail: unknown, targets: CommandTargets): void {
  switch (detail) {
    case 'zoom-in':
      targets.zoom('in');
      break;
    case 'zoom-out':
      targets.zoom('out');
      break;
    case 'zoom-reset':
      targets.zoom('reset');
      break;
    case 'back':
      targets.history('back');
      break;
    case 'forward':
      targets.history('forward');
      break;
    case 'show-export':
      targets.showExport();
      break;
  }
}
