// The panel opens by itself only by the viewer setting, only when it is closed, and only after
// a build with an error; an open panel keeps the tab it shows. Edit opens the document in the
// editor set, or chooses an editor when none is set.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { Problem, Severity } from '../src/shared/protocol';
import { DEFAULT_VIEWER } from '../src/shared/viewer';
import { editAction, opensProblems } from '../src/tools/state/viewer';

function problem(severity: Severity): Problem {
  return {
    kind: 'diagnostic', severity, id: 'flm.x', data: {}, message: 'x',
    place: null, frames: [], bytes: null, excerpt: null,
  };
}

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
