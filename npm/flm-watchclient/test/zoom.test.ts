// The zoom of the output: the keys, the levels and their ends, and the steps of the wheel
// over the status bar's label.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { ZoomKeyEvent } from '../src/shared/zoom';
import { zoomKey } from '../src/shared/zoom';
import { ZOOMS, percent, steppedZoom, wheelSteps, zoomAfter } from '../src/tools/state/zoom';

/** A key event of `key`, with the modifiers given. */
function key(name: string, fields: Partial<ZoomKeyEvent> = {}): ZoomKeyEvent {
  return { key: name, ctrlKey: false, metaKey: false, altKey: false, ...fields };
}

test('Ctrl or Cmd with = or + zooms in, with - or _ zooms out, with 0 resets', () => {
  for (const modifier of [{ ctrlKey: true }, { metaKey: true }]) {
    assert.equal(zoomKey(key('=', modifier)), 'in');
    assert.equal(zoomKey(key('+', modifier)), 'in');
    assert.equal(zoomKey(key('-', modifier)), 'out');
    assert.equal(zoomKey(key('_', modifier)), 'out');
    assert.equal(zoomKey(key('0', modifier)), 'reset');
    assert.equal(zoomKey(key('1', modifier)), null);
    assert.equal(zoomKey(key('p', modifier)), null);
  }
});

test('a zoom key needs Ctrl or Cmd, and no Alt', () => {
  assert.equal(zoomKey(key('=')), null);
  assert.equal(zoomKey(key('0')), null);
  assert.equal(zoomKey(key('=', { ctrlKey: true, altKey: true })), null);
  assert.equal(zoomKey(key('-', { metaKey: true, altKey: true })), null);
});

test('the levels go from 25% to 500%, and a step stops at either end', () => {
  assert.equal(ZOOMS[0], 0.25);
  assert.equal(ZOOMS[ZOOMS.length - 1], 5);
  assert.ok(ZOOMS.includes(1));
  assert.ok(ZOOMS.every((zoom, index) => index === 0 || zoom > ZOOMS[index - 1]));
  assert.equal(steppedZoom(1, 1), 1.1);
  assert.equal(steppedZoom(1, -1), 0.9);
  assert.equal(steppedZoom(5, 1), 5);
  assert.equal(steppedZoom(0.25, -1), 0.25);
  assert.equal(steppedZoom(4, 1), 5);
  assert.equal(steppedZoom(0.33, -1), 0.25);
  // From a level between two steps, such as a PDF page fitted to the view.
  assert.equal(steppedZoom(0.87, 1), 0.9);
  assert.equal(steppedZoom(0.87, -1), 0.75);
});

test('a command steps the level, or sets the default level', () => {
  assert.equal(zoomAfter(1.5, 'in', 1), 1.75);
  assert.equal(zoomAfter(1.5, 'out', 1), 1.25);
  assert.equal(zoomAfter(1.5, 'reset', 1), 1);
  assert.equal(zoomAfter(2, 'reset', 0.87), 0.87);
  assert.equal(percent(1.1), '110%');
  assert.equal(percent(0.33), '33%');
});

test('a notch of a mouse\'s wheel makes one step: in when turned away from the reader', () => {
  assert.deepEqual(wheelSteps(0, { deltaY: -100, deltaMode: 0 }, 800), { step: 1, rest: 0 });
  assert.deepEqual(wheelSteps(0, { deltaY: 100, deltaMode: 0 }, 800), { step: -1, rest: 0 });
  assert.deepEqual(wheelSteps(0, { deltaY: 120, deltaMode: 0 }, 800), { step: -1, rest: 0 });
  // Three lines, as some browsers give a notch.
  assert.deepEqual(wheelSteps(0, { deltaY: -3, deltaMode: 1 }, 800), { step: 1, rest: 0 });
  // One event makes at most one step.
  assert.deepEqual(wheelSteps(0, { deltaY: -1000, deltaMode: 0 }, 800), { step: 1, rest: 0 });
  assert.deepEqual(wheelSteps(0, { deltaY: 1, deltaMode: 2 }, 800), { step: -1, rest: 0 });
});

test('small pixel deltas add up to a step every 40 pixels', () => {
  let rest = 0;
  const steps: number[] = [];
  for (let i = 0; i < 20; i += 1) {
    const counted = wheelSteps(rest, { deltaY: -5, deltaMode: 0 }, 800);
    rest = counted.rest;
    steps.push(counted.step);
  }
  assert.deepEqual(steps.map((step, index) => (step === 0 ? null : index)).filter((index) => index !== null), [7, 15]);
  assert.equal(rest, -20);
  // Opposite deltas cancel.
  assert.deepEqual(wheelSteps(-30, { deltaY: 30, deltaMode: 0 }, 800), { step: 0, rest: 0 });
});
