// The messages of Back and Forward in the HTML view, between the tools page and the page
// script: each read from its data, and data that is not one left out.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CHANNEL, envelope, readToPage, readToTools } from '../src/shared/messages';

const FROM = { id: 'sec-intro', fraction: 0.5 };
const TO = { id: null, fraction: 0 };

test('a link followed in the page, with the place it left and the place it went to, is read by the tools page', () => {
  assert.deepEqual(readToTools(envelope({ type: 'link-followed', from: FROM, to: TO })), { type: 'link-followed', from: FROM, to: TO });
  for (const fields of [{ from: FROM }, { to: TO }, { from: FROM, to: { id: 'x' } }, { from: 'sec-intro', to: TO },
    { from: FROM, to: { id: 'x', fraction: 2 } }]) {
    assert.equal(readToTools({ channel: CHANNEL, type: 'link-followed', ...fields }), null, JSON.stringify(fields));
  }
});

test('a step of the history asked from the page is read by the tools page', () => {
  assert.deepEqual(readToTools(envelope({ type: 'history-asked', step: 'back' })), { type: 'history-asked', step: 'back' });
  assert.deepEqual(readToTools(envelope({ type: 'history-asked', step: 'forward' })), { type: 'history-asked', step: 'forward' });
  for (const step of ['Back', 'up', '', null, 1, undefined]) {
    assert.equal(readToTools({ channel: CHANNEL, type: 'history-asked', step }), null, String(step));
  }
});

test('a place to scroll to is read by the page script', () => {
  assert.deepEqual(readToPage(envelope({ type: 'scroll-to', place: FROM })), { type: 'scroll-to', place: FROM });
  assert.deepEqual(readToPage(envelope({ type: 'scroll-to', place: TO })), { type: 'scroll-to', place: TO });
  for (const place of [undefined, null, 'sec-intro', { id: 'sec-intro' }, { id: '', fraction: 0 }, { id: 'x', fraction: -1 }]) {
    assert.equal(readToPage({ channel: CHANNEL, type: 'scroll-to', place }), null, JSON.stringify(place));
  }
});

test('each message is read by its own part alone, and only on the preview\'s channel', () => {
  assert.equal(readToPage(envelope({ type: 'link-followed', from: FROM, to: TO })), null);
  assert.equal(readToPage(envelope({ type: 'history-asked', step: 'back' })), null);
  assert.equal(readToTools(envelope({ type: 'scroll-to', place: FROM })), null);
  assert.equal(readToTools({ channel: 'other', type: 'history-asked', step: 'back' }), null);
  assert.equal(readToPage({ type: 'scroll-to', place: FROM }), null);
});
