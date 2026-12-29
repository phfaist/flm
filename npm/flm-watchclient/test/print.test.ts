// The print key: Ctrl or Cmd with P, without Shift or Alt.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { PrintKeyEvent } from '../src/shared/print';
import { printKey } from '../src/shared/print';

/** A key event of `key`, with the modifiers given. */
function key(name: string, fields: Partial<PrintKeyEvent> = {}): PrintKeyEvent {
  return { key: name, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...fields };
}

test('Ctrl or Cmd with P prints, with the letter in either case', () => {
  for (const modifier of [{ ctrlKey: true }, { metaKey: true }, { ctrlKey: true, metaKey: true }]) {
    assert.equal(printKey(key('p', modifier)), true);
    assert.equal(printKey(key('P', modifier)), true);
  }
});

test('P alone, or with Shift or Alt, does not print', () => {
  assert.equal(printKey(key('p')), false);
  assert.equal(printKey(key('p', { shiftKey: true })), false);
  assert.equal(printKey(key('p', { altKey: true })), false);
  for (const modifier of [{ ctrlKey: true }, { metaKey: true }]) {
    assert.equal(printKey(key('P', { ...modifier, shiftKey: true })), false);
    assert.equal(printKey(key('p', { ...modifier, altKey: true })), false);
    assert.equal(printKey(key('p', { ...modifier, shiftKey: true, altKey: true })), false);
  }
});

test('Ctrl or Cmd with another key does not print', () => {
  for (const modifier of [{ ctrlKey: true }, { metaKey: true }]) {
    for (const other of ['o', 'q', '=', '0', 'Enter', 'Control', 'Meta']) {
      assert.equal(printKey(key(other, modifier)), false, other);
    }
  }
});
