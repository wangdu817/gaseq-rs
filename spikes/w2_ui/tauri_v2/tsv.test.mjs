import { test } from 'node:test';
import assert from 'node:assert/strict';
import { decode, encode, preview } from './web/tsv.js';
test('IEEE 754 and comma-bearing raw identifiers survive CRLF TSV', () => {
  const rows = [['C2H2,acetylene', Number.MAX_VALUE], ['C5H9B-C,DOOH', -Number.MAX_VALUE],
    ['=公式', -0], ['OH-\t\\\r\n', Number.MIN_VALUE], ['硅', -1e-210]];
  const encoded = encode(rows);
  assert.match(encoded, /\\s=公式\t-0\r\n/);
  assert.deepEqual(decode(encoded), rows);
});
test('whole-batch validation precedes apply', () => {
  const ids = ['H2', 'O2', 'H2O', 'AR'];
  const original = [2,1,0,7];
  assert.deepEqual(preview('H2\t3\nO2\t0.5', ids, original), [3,0.5,0,7]);
  for (const invalid of ['H2\t1\t2', 'H2\t1\nH2\t2', 'OH-\t1', 'O2\t-1', 'H2\t ', 'H2\tInfinity']) {
    assert.throws(() => preview(invalid, ids, original));
  }
  assert.deepEqual(original, [2,1,0,7]);
});
