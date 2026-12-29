// The program the tools page is shown in: the marker `app` in the query of its address, and
// the commands that the program's menu sends.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { ZoomAction } from '../src/shared/zoom';
import type { HistoryStep } from '../src/shared/history';
import { marksApp, runCommand } from '../src/tools/state/host';

test('the marker app is read from the query, alone or among other parameters', () => {
  assert.equal(marksApp('?app'), true);
  assert.equal(marksApp('?app='), true);
  assert.equal(marksApp('?tab=export&app'), true);
  assert.equal(marksApp(''), false);
  assert.equal(marksApp('?'), false);
  assert.equal(marksApp('?application'), false);
  assert.equal(marksApp('?tab=app'), false);
});

/** The commands that `runCommand` carried out for `detail`, in order. */
function commandsOf(detail: unknown): string[] {
  const done: string[] = [];
  runCommand(detail, {
    zoom: (action: ZoomAction) => done.push(`zoom ${action}`),
    history: (step: HistoryStep) => done.push(`history ${step}`),
    showExport: () => done.push('show export'),
  });
  return done;
}

test('each command of the menu runs once on its target', () => {
  assert.deepEqual(commandsOf('zoom-in'), ['zoom in']);
  assert.deepEqual(commandsOf('zoom-out'), ['zoom out']);
  assert.deepEqual(commandsOf('zoom-reset'), ['zoom reset']);
  assert.deepEqual(commandsOf('show-export'), ['show export']);
  assert.deepEqual(commandsOf('back'), ['history back']);
  assert.deepEqual(commandsOf('forward'), ['history forward']);
});

test('a detail that names no command does nothing', () => {
  for (const detail of ['zoom', 'in', 'Zoom-In', 'Back', 'history', '', null, undefined, 1, { command: 'zoom-in' }]) {
    assert.deepEqual(commandsOf(detail), []);
  }
});
