// The tabs that the tools page offers: in the window of a program, which has a Preferences
// window for the viewer settings, every tab but the Viewer tab.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { TabHost } from '../src/tools/tabs';
import { tabsOffered } from '../src/tools/tabs';

/** The identifiers of the tabs offered to `host`, in their order. */
function offered(host: TabHost): string[] {
  return tabsOffered(host).map((tab) => tab.id);
}

test('the Viewer tab is offered outside the window of a program alone', () => {
  for (const help of [true, false]) {
    const outside = offered({ help, inApp: false });
    assert.ok(outside.includes('viewer'));
    assert.deepEqual(offered({ help, inApp: true }), outside.filter((id) => id !== 'viewer'));
  }
});
