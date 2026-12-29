// The program the tools page is shown in (`PROTOCOL.md`, "In the window of a program"):
// whether its address carries the marker `app`, read once, and the commands that the
// program's menu sends, to the tools page and to the help browser alone.

import { stepHelp } from './help';
import type { CommandTargets } from './state/host';
import { COMMAND_EVENT, marksApp, runCommand } from './state/host';
import { focusTab } from './state/store';
import { historyShown } from './view-history';
import { zoomShown } from './zoom';

/**
 * Whether the tools page is shown in a window of a program whose own menu carries the
 * tools page's commands and their keys: the marker `app` in the query of the address the
 * page was loaded at. The tools page then takes no key itself, and tells the page in its
 * frame, which takes none either.
 */
export const IN_APP = marksApp(window.location.search);

/** Carries out on `targets` the commands that a program sends by the event `COMMAND_EVENT` on the page's window. */
function takeCommandsOn(targets: CommandTargets): void {
  window.addEventListener(COMMAND_EVENT, (event) => {
    runCommand((event as CustomEvent<unknown>).detail, targets);
  });
}

/** Carries out the commands that a program sends to the tools page: each runs as the key or the button of the same command does. */
export function takeCommands(): void {
  takeCommandsOn({ zoom: zoomShown, history: historyShown, showExport: () => focusTab('export') });
}

/**
 * Carries out the commands that a program sends to the help browser alone: `back` and
 * `forward` step the help's history, as its Back and Forward buttons do; the other commands
 * do nothing there.
 */
export function takeHelpCommands(): void {
  takeCommandsOn({ zoom: () => {}, history: stepHelp, showExport: () => {} });
}
