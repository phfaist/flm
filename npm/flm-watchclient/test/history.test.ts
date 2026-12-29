// The history of the places of the PDF view: the jumps recorded, Back and Forward, a jump
// after going back, the history read from the session storage, and the keys that step it.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { HistoryKeyEvent } from '../src/shared/history';
import { historyKey } from '../src/shared/history';
import type { History } from '../src/tools/state/history';
import { NO_HISTORY, canGoBack, canGoForward, canStep, current, jump, readHistory, stepped } from '../src/tools/state/history';
import type { Place } from '../src/tools/views/pdf-links';
import { isPlace } from '../src/tools/views/pdf-links';

const place = (index: number, fraction = 0): Place => ({ index, fraction });

test('a jump records the place it leaves, then the place it goes to', () => {
  const history = jump(NO_HISTORY, place(0, 0.5), place(3, 0.25));
  assert.deepEqual(history.visits, [place(0, 0.5), place(3, 0.25)]);
  assert.deepEqual(current(history), place(3, 0.25));
  assert.equal(canGoBack(history), true);
  assert.equal(canGoForward(history), false);
});

test('Back returns to the place a link was followed from, and Forward to the place of the link', () => {
  let history: History<Place> = jump(NO_HISTORY, place(0, 0.5), place(3, 0.25));
  history = stepped(history, 'back');
  assert.deepEqual(current(history), place(0, 0.5));
  assert.equal(canStep(history, 'back'), false);
  assert.equal(canStep(history, 'forward'), true);
  history = stepped(history, 'forward');
  assert.deepEqual(current(history), place(3, 0.25));
  assert.deepEqual(history.visits, [place(0, 0.5), place(3, 0.25)]);
  // With nothing to go to, the history stays as it is.
  assert.equal(canStep(history, 'forward'), false);
  assert.deepEqual(stepped(history, 'forward'), history);
  assert.equal(canStep(NO_HISTORY, 'back'), false);
});

test('a jump records the place it leaves in place of the place shown, and drops the places ahead', () => {
  // A second jump, from further down the page of the first: its place replaces the first's.
  let history: History<Place> = jump(jump(NO_HISTORY, place(0), place(3)), place(3, 0.1), place(7));
  assert.deepEqual(history.visits, [place(0), place(3, 0.1), place(7)]);
  history = stepped(stepped(history, 'back'), 'back');
  assert.deepEqual(current(history), place(0));
  history = jump(history, place(1), place(5));
  assert.deepEqual(history.visits, [place(1), place(5)]);
  assert.equal(canGoForward(history), false);
});

test('a stored history is read back, and a malformed one is left out', () => {
  const history = stepped(jump(jump(NO_HISTORY, place(0), place(3, 0.25)), place(3, 0.5), place(1, 0.75)), 'back');
  assert.deepEqual(readHistory(JSON.stringify(history), isPlace), history);
  assert.deepEqual(readHistory(JSON.stringify(NO_HISTORY), isPlace), NO_HISTORY);
  const malformed = [
    null,
    '',
    'not JSON',
    '[]',
    '{}',
    'null',
    '{"visits": {}, "at": 0}',
    '{"visits": [{"index": 0, "fraction": 0}]}',
    '{"visits": [{"index": 0, "fraction": 0}], "at": 1}',
    '{"visits": [{"index": 0, "fraction": 0}], "at": -1}',
    '{"visits": [{"index": 0, "fraction": 0}], "at": 0.5}',
    '{"visits": [], "at": 0}',
    '{"visits": [{"index": -1, "fraction": 0}], "at": 0}',
    '{"visits": [{"index": 1.5, "fraction": 0}], "at": 0}',
    '{"visits": [{"index": "1", "fraction": 0}], "at": 0}',
    '{"visits": [{"index": 1, "fraction": 2}], "at": 0}',
    '{"visits": [{"index": 1}], "at": 0}',
    '{"visits": [null], "at": 0}',
  ];
  for (const text of malformed) assert.equal(readHistory(text, isPlace), null, String(text));
});

/** A key event of the key `key`, with the modifiers given. */
function key(name: string, modifiers: Partial<HistoryKeyEvent> = {}): HistoryKeyEvent {
  return { key: name, altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, ...modifiers };
}

test('Alt+Left steps back and Alt+Right forward, without another modifier', () => {
  assert.equal(historyKey(key('ArrowLeft', { altKey: true })), 'back');
  assert.equal(historyKey(key('ArrowRight', { altKey: true })), 'forward');
  assert.equal(historyKey(key('ArrowLeft')), null);
  assert.equal(historyKey(key('ArrowUp', { altKey: true })), null);
  for (const modifier of ['ctrlKey', 'metaKey', 'shiftKey'] as const) {
    assert.equal(historyKey(key('ArrowLeft', { altKey: true, [modifier]: true })), null, modifier);
    assert.equal(historyKey(key('ArrowRight', { altKey: true, [modifier]: true })), null, modifier);
  }
});
