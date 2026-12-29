// The tools page of the live preview: the page at `/.flm-preview/`, which shows the
// document's output beside the preview's tools. `PROTOCOL.md` specifies what it expects of
// the server and the messages it exchanges with the page script of the page in its frame.
// The same files, at `/.flm-preview/help`, show the help browser alone, and at
// `/.flm-preview/preferences`, served by the server of the viewer settings alone, the
// viewer settings alone. All three take the theme and the size of the controls of the
// viewer settings. The tools page takes the zoom keys, the print key and the keys of the
// history of the output view shown, except in the window of a program whose menu carries
// the commands (`IN_APP`); it takes the mouse's back and forward buttons in either. The
// tools page carries out the commands that a program's menu sends; the help browser,
// `back` and `forward`.

import { effect } from '@preact/signals';
import { render } from 'preact';
import { HELP_BROWSER } from '../shared/help';
import { PREFERENCES } from '../shared/viewer';
import { App } from './app';
import { followState, showIcon } from './browser-tab';
import { IN_APP, takeCommands, takeHelpCommands } from './host';
import { HelpBrowser } from './panels/help';
import { Preferences } from './panels/preferences';
import { takePrintKey } from './print';
import { viewer } from './state/store';
import { connect } from './stream';
import { takeHistoryButtons, takeHistoryKeys } from './view-history';
import { takeZoomKeys } from './zoom';

const root = document.getElementById('flm-tools');
if (root !== null) {
  connect();
  // The stylesheet takes the light or the dark colors, and the size of the controls, by
  // these attributes (`tools.css`).
  effect(() => {
    const { theme, controlsSize } = viewer.value.settings;
    document.documentElement.dataset.theme = theme;
    document.documentElement.dataset.controlsSize = controlsSize;
  });
  if (window.location.pathname === HELP_BROWSER) {
    showIcon('circle-help');
    takeHelpCommands();
    render(<HelpBrowser />, root);
  } else if (window.location.pathname === PREFERENCES) {
    showIcon('settings');
    render(<Preferences />, root);
  } else {
    followState();
    if (!IN_APP) {
      takeZoomKeys();
      takePrintKey();
      takeHistoryKeys();
    }
    takeHistoryButtons();
    takeCommands();
    render(<App />, root);
  }
}
