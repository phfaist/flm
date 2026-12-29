// The viewer settings as the tools page reads them, a value it does not understand taking
// its default. The panel opens by itself only by the viewer setting, only when it is closed,
// and only after a build with an error; an open panel keeps the tab it shows. Edit opens the
// document in the editor set, or chooses an editor when none is set.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { Problem, Severity } from '../src/shared/protocol';
import { DEFAULT_VIEWER, ZOOM_PERCENTS, readViewer, zoomPercent } from '../src/shared/viewer';
import { ZOOMS } from '../src/tools/state/zoom';
import { editAction, opensProblems } from '../src/tools/state/viewer';

function problem(severity: Severity): Problem {
  return {
    kind: 'diagnostic', severity, id: 'flm.x', data: {}, message: 'x',
    place: null, frames: [], bytes: null, excerpt: null,
  };
}

test('the levels of the zoom are whole percents from 25 to 500, read as levels, 1 for 100%', () => {
  const read = readViewer({ html_zoom: 125, pdf_zoom: 67, controls_size: 'large' });
  assert.equal(read?.htmlZoom, 1.25);
  assert.equal(read?.pdfZoom, 0.67);
  assert.equal(read?.controlsSize, 'large');
  // The ends of the range.
  assert.equal(readViewer({ html_zoom: 25, pdf_zoom: 500 })?.htmlZoom, 0.25);
  assert.equal(readViewer({ html_zoom: 500 })?.htmlZoom, 5);
  assert.equal(readViewer({ pdf_zoom: 25 })?.pdfZoom, 0.25);
  // `null`, the PDF's level that fits the first page to the view.
  assert.equal(readViewer({ pdf_zoom: null })?.pdfZoom, null);
  // Left out: the defaults.
  const defaults = readViewer({});
  assert.deepEqual(
    [defaults?.htmlZoom, defaults?.pdfZoom, defaults?.controlsSize],
    [DEFAULT_VIEWER.htmlZoom, DEFAULT_VIEWER.pdfZoom, DEFAULT_VIEWER.controlsSize],
  );
  assert.deepEqual([DEFAULT_VIEWER.htmlZoom, DEFAULT_VIEWER.pdfZoom, DEFAULT_VIEWER.controlsSize], [1, null, 'normal']);
});

test('a level out of the range, not a whole number or not a number, and an unknown size, take their defaults', () => {
  for (const value of [24, 501, 0, -100, 125.5, '125', true, null, [125], { percent: 125 }, Number.NaN, Infinity]) {
    const read = readViewer({ html_zoom: value, pdf_zoom: value, controls_size: value });
    assert.equal(read?.htmlZoom, 1, String(value));
    assert.equal(read?.pdfZoom, null, String(value));
    assert.equal(read?.controlsSize, 'normal', String(value));
  }
  for (const size of ['huge', 'Large', 'normal ', '']) assert.equal(readViewer({ controls_size: size })?.controlsSize, 'normal');
  // The other settings are read all the same.
  assert.equal(readViewer({ html_zoom: 'big', theme: 'dark' })?.theme, 'dark');
});

test('each level of the steps is stored as the whole percent it shows, within the range', () => {
  assert.equal(ZOOMS[0] * 100, ZOOM_PERCENTS.least);
  assert.equal(ZOOMS[ZOOMS.length - 1] * 100, ZOOM_PERCENTS.greatest);
  for (const zoom of ZOOMS) {
    const stored = zoomPercent(zoom);
    assert.ok(Number.isInteger(stored), String(zoom));
    assert.equal(readViewer({ html_zoom: stored })?.htmlZoom, zoom);
  }
  // A level of the wheel or of a pinch is rounded.
  assert.equal(zoomPercent(1.2345), 123);
  assert.equal(zoomPercent(1.1), 110);
});

test('a build opens a closed panel on Problems only when the setting is on and it has an error', () => {
  const on = { ...DEFAULT_VIEWER, openProblemsOnErrors: true };
  const errors = [problem('warning'), problem('error')];
  assert.equal(opensProblems(on, false, errors), true);
  assert.equal(opensProblems(on, false, [problem('warning'), problem('note')]), false);
  assert.equal(opensProblems(on, false, []), false);
  // Off, the default: no build opens the panel.
  assert.equal(opensProblems(DEFAULT_VIEWER, false, errors), false);
  // An open panel keeps the tab it shows.
  assert.equal(opensProblems(on, true, errors), false);
});

test('Edit opens the document at its first line in the editor set, or chooses an editor when none is set', () => {
  const editors = [
    { name: 'code', label: 'Visual Studio Code', available: true },
    { name: 'custom', label: 'Custom command', available: true },
  ];
  const target = { file: 'paper.flm', line: 1, column: 1 };
  const code = editAction({ ...DEFAULT_VIEWER, editor: 'code' }, editors, 'paper.flm');
  assert.equal(code.kind, 'open');
  assert.deepEqual(code.kind === 'open' && code.target, target);
  assert.match(code.title, /Visual Studio Code/);
  // The editor command has no name of an editor to give.
  const custom = editAction({ ...DEFAULT_VIEWER, editor: 'custom' }, editors, 'paper.flm');
  assert.deepEqual(custom.kind === 'open' && custom.target, target);
  assert.doesNotMatch(custom.title, /Custom command/);
  // No editor set: a click chooses one.
  assert.equal(editAction(DEFAULT_VIEWER, editors, 'paper.flm').kind, 'choose');
});
