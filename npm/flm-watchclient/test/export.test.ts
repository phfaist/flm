// The Export tab's box, buttons and command line, for a document with errors, with warnings
// alone, with neither, and after an export refused for the document's errors; its buttons
// with and without a place chooser; and its state after each outcome of an export.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { Export, ExportResult } from '../src/tools/state/export';
import { afterExport, commandShown, exportButtons, exportForm, resultAfterBuild, resultFor } from '../src/tools/state/export';

const PROBLEMS = { kind: 'problems' } as const;

const NAME = {
  command: 'flm render -p html -o paper.html paper.flm --view',
  commandContinuing: 'flm render -p html --continue-with-errors -o paper.html paper.flm --view',
};

test('with errors, the box holds the checkbox, which enables the buttons and the option of the command', () => {
  const unchecked = exportForm({ errors: 3, warnings: 1, notes: 2 }, false, null);
  assert.deepEqual(unchecked.box, { text: 'The document has 3 errors and 1 warning.', confirm: true, link: PROBLEMS });
  assert.equal(unchecked.enabled, false);
  assert.equal(commandShown(NAME, unchecked.continuing), NAME.command);
  const checked = exportForm({ errors: 1, warnings: 0, notes: 0 }, true, null);
  assert.deepEqual(checked.box, { text: 'The document has 1 error.', confirm: true, link: PROBLEMS });
  assert.equal(checked.enabled, true);
  assert.equal(commandShown(NAME, checked.continuing), NAME.commandContinuing);
});

test('with warnings alone, the box states their count, without the checkbox or the option', () => {
  for (const confirmed of [false, true]) {
    const form = exportForm({ errors: 0, warnings: 2, notes: 1 }, confirmed, null);
    assert.deepEqual(form.box, { text: 'The document has 2 warnings.', confirm: false, link: PROBLEMS });
    assert.equal(form.enabled, true);
    assert.equal(commandShown(NAME, form.continuing), NAME.command);
  }
});

test('with neither errors nor warnings, there is no box, and the command has no option', () => {
  for (const confirmed of [false, true]) {
    const form = exportForm({ errors: 0, warnings: 0, notes: 4 }, confirmed, null);
    assert.equal(form.box, null);
    assert.equal(form.enabled, true);
    assert.equal(commandShown(NAME, form.continuing), NAME.command);
  }
});

test('after an export refused for the document\'s errors, the box holds the server\'s line, the checkbox and the log, whatever the preview shows', () => {
  const reason = 'Document with 2 errors: an export despite the errors must be confirmed';
  const refused: ExportResult = { kind: 'refused', reason, log: 'error: one\nerror: two', documentErrors: true };
  for (const counts of [{ errors: 0, warnings: 0, notes: 0 }, { errors: 0, warnings: 1, notes: 0 }, { errors: 1, warnings: 0, notes: 0 }]) {
    const unchecked = exportForm(counts, false, refused);
    assert.deepEqual(unchecked.box, { text: reason, confirm: true, link: { kind: 'log', log: 'error: one\nerror: two' } });
    assert.equal(unchecked.enabled, false);
    assert.equal(commandShown(NAME, unchecked.continuing), NAME.command);
    const checked = exportForm(counts, true, refused);
    assert.equal(checked.enabled, true);
    assert.equal(commandShown(NAME, checked.continuing), NAME.commandContinuing);
  }
  // Another refusal, with the same line, is decided by its status alone: no box from it.
  const failed: ExportResult = { ...refused, documentErrors: false };
  assert.equal(exportForm({ errors: 0, warnings: 0, notes: 0 }, false, failed).box, null);
  assert.equal(exportForm({ errors: 0, warnings: 0, notes: 0 }, false, { kind: 'saved', name: 'paper.pdf', folder: '/home/me/notes' }).box, null);
  // The refusal shows under the build type exported alone, and goes once the stream reports
  // the problems again; any other result stays.
  const last = { profile: 'pdf', result: refused };
  assert.equal(resultFor(last, 'pdf'), refused);
  assert.equal(resultFor(last, 'html'), null);
  assert.equal(resultAfterBuild(last), null);
  for (const kept of [{ profile: 'pdf', result: failed }, { profile: 'pdf', result: { kind: 'saved', name: 'paper.pdf', folder: '/home/me/notes' } as const }]) {
    assert.equal(resultAfterBuild(kept), kept);
  }
});

test('with a place chooser, the buttons are Save as sibling and Export as…; without, Save as sibling and Download', () => {
  const labels = (exportAs: boolean, running: Parameters<typeof exportButtons>[1], name: string | null) =>
    exportButtons(exportAs, running, name).map(({ action, label, primary }) => [action, label, primary]);
  assert.deepEqual(labels(true, null, 'paper.pdf'), [['save', 'Save as sibling “paper.pdf”', true], ['save_as', 'Export as…', false]]);
  assert.deepEqual(labels(false, null, null), [['save', 'Save as sibling', true], ['download', 'Download', false]]);
  // While an export runs, the button that started it says so.
  assert.deepEqual(labels(true, 'save_as', 'paper.pdf'), [['save', 'Save as sibling “paper.pdf”', true], ['save_as', 'Exporting…', false]]);
  assert.deepEqual(labels(true, 'save', 'paper.pdf'), [['save', 'Saving…', true], ['save_as', 'Export as…', false]]);
  assert.deepEqual(labels(false, 'download', null), [['save', 'Save as sibling', true], ['download', 'Downloading…', false]]);
});

test('after Export as…, the tab shows where the export was written, is left as it was when the choice was cancelled, and shows a refusal', () => {
  const earlier = { profile: 'pdf', result: { kind: 'saved', name: 'paper.pdf', folder: '/home/me/notes' } as const };
  const running: Export = { profile: 'pdf', confirmed: true, running: 'save_as', last: earlier };
  // Written: the result names the folder and the main file.
  const written = { kind: 'saved', name: 'final.pdf', folder: '/home/me/out' } as const;
  assert.deepEqual(afterExport(running, 'pdf', written), { profile: 'pdf', confirmed: true, running: null, last: { profile: 'pdf', result: written } });
  // Cancelled: no export runs, and the tab is as it was, the earlier result included.
  assert.deepEqual(afterExport(running, 'pdf', { kind: 'cancelled' }), { ...running, running: null });
  // Refused: the result says why; a refusal for the document's errors clears the checkbox.
  const failed: ExportResult = { kind: 'refused', reason: 'Failed to write ‘final.pdf’', log: null, documentErrors: false };
  assert.deepEqual(afterExport(running, 'pdf', failed), { profile: 'pdf', confirmed: true, running: null, last: { profile: 'pdf', result: failed } });
  const forErrors: ExportResult = { ...failed, documentErrors: true };
  assert.deepEqual(afterExport(running, 'pdf', forErrors), { profile: 'pdf', confirmed: false, running: null, last: { profile: 'pdf', result: forErrors } });
  // A download leaves no result.
  assert.deepEqual(afterExport({ ...running, running: 'download' }, 'pdf', { kind: 'downloaded' }), { ...running, running: null, last: null });
});
