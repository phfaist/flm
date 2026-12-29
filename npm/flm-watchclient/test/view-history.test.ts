// The histories of the output views, one of each kind of view (PDF, HTML) for each document:
// kept apart, in memory and in the storage, and read back from the storage.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { NO_HISTORY } from '../src/tools/state/history';
import type { HistoryStorage } from '../src/tools/view-history';
import { ViewHistories } from '../src/tools/view-history';

/** A stand-in for the window's session storage. */
function storage(): HistoryStorage & { items: Map<string, string> } {
  const items = new Map<string, string>();
  return { items, getItem: (key) => items.get(key) ?? null, setItem: (key, value) => void items.set(key, value) };
}

const PDF_FROM = { index: 0, fraction: 0.5 };
const PDF_TO = { index: 3, fraction: 0.25 };
const HTML_FROM = { id: 'sec-intro', fraction: 0.5 };
const HTML_TO = { id: 'sec-recap', fraction: 0 };

test('the history of each kind of view of a document is its own', () => {
  const stored = storage();
  const histories = new ViewHistories(() => stored);
  histories.jump('html', 'paper.flm', HTML_FROM, HTML_TO);
  assert.deepEqual(histories.of('html', 'paper.flm'), { visits: [HTML_FROM, HTML_TO], at: 1 });
  assert.deepEqual(histories.of('pdf', 'paper.flm'), NO_HISTORY);
  assert.equal(histories.step('pdf', 'paper.flm', 'back'), null);
  histories.jump('pdf', 'paper.flm', PDF_FROM, PDF_TO);
  assert.deepEqual(histories.step('pdf', 'paper.flm', 'back'), PDF_FROM);
  // The HTML view's history did not move.
  assert.deepEqual(histories.of('html', 'paper.flm'), { visits: [HTML_FROM, HTML_TO], at: 1 });
  assert.deepEqual(histories.step('html', 'paper.flm', 'back'), HTML_FROM);
  assert.deepEqual(histories.step('html', 'paper.flm', 'forward'), HTML_TO);
  // Another document has histories of its own.
  assert.deepEqual(histories.of('html', 'notes.flm'), NO_HISTORY);
});

test('each history is stored under a key of its own, and read back from the storage', () => {
  const stored = storage();
  const histories = new ViewHistories(() => stored);
  histories.jump('html', 'paper.flm', HTML_FROM, HTML_TO);
  histories.jump('pdf', 'paper.flm', PDF_FROM, PDF_TO);
  histories.step('pdf', 'paper.flm', 'back');
  assert.equal(stored.items.size, 2);
  // A tools page loaded again in the same tab reads both.
  const again = new ViewHistories(() => stored);
  assert.deepEqual(again.of('html', 'paper.flm'), { visits: [HTML_FROM, HTML_TO], at: 1 });
  assert.deepEqual(again.of('pdf', 'paper.flm'), { visits: [PDF_FROM, PDF_TO], at: 0 });
});

test('a stored history whose places are of another kind of view is left out', () => {
  const stored = storage();
  new ViewHistories(() => stored).jump('pdf', 'paper.flm', PDF_FROM, PDF_TO);
  const [[key, value]] = [...stored.items];
  // The PDF view's history, under the key of the HTML view's.
  stored.items.set(key!.replace('pdf', 'html'), value!);
  assert.deepEqual(new ViewHistories(() => stored).of('html', 'paper.flm'), NO_HISTORY);
});
