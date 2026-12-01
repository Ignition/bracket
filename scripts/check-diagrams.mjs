// The relation diagrams are hand-placed coordinates. A diagram that depicts
// the wrong relation is worse than none, because it is read as fact and there
// is no number beside it to contradict it. This reads the coordinates out of
// app.js and checks each one really does stand in the relation it is labelled
// with, using the same interval logic the protocol uses.
//
// Run: node scripts/check-diagrams.mjs

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const source = readFileSync(join(here, '..', 'web', 'app.js'), 'utf8');

const yoursMatch = source.match(/const YOURS = \[(\d+), (\d+)\];/);
if (!yoursMatch) {
  console.error('could not find YOURS in app.js');
  process.exit(1);
}
const yours = [Number(yoursMatch[1]), Number(yoursMatch[2])];

const entries = [
  ...source.matchAll(
    /^\s{2}(\w+):\s*\{\s*group: '(\w+)',[^}]*?box: \[(\d+), (\d+)\]/gm,
  ),
].map(([, name, group, from, to]) => ({
  name,
  group,
  box: [Number(from), Number(to)],
}));

/** The same six-way relation the Rust reference implements. */
function relation([al, ah], [bl, bh]) {
  if (bl > ah) return 'above';
  if (bh < al) return 'below';
  if (bl <= al && bh >= ah) return 'brackets';
  if (bl >= al && bh <= ah) return 'inside';
  return bh > ah ? 'covers_upper' : 'covers_lower';
}

const EXPECTED_GROUP = {
  above: 'higher',
  covers_upper: 'higher',
  brackets: 'agree',
  inside: 'agree',
  covers_lower: 'lower',
  below: 'lower',
};

let failures = 0;
const check = (ok, label, detail) => {
  console.log(`  ${ok ? 'ok   ' : 'FAIL '} ${label}${ok || !detail ? '' : ` -- ${detail}`}`);
  if (!ok) failures += 1;
};

console.log(`your bar is [${yours}]; ${entries.length} relations found\n`);
check(entries.length === 6, 'all six relations have a diagram', `found ${entries.length}`);

for (const entry of entries) {
  const drawn = relation(yours, entry.box);
  check(drawn === entry.name, `${entry.name} is drawn as ${entry.name}`, `drawn as ${drawn}`);
  check(
    entry.group === EXPECTED_GROUP[entry.name],
    `${entry.name} is grouped as ${EXPECTED_GROUP[entry.name]}`,
    `grouped as ${entry.group}`,
  );
}

// A viewer should be able to see the disjoint ones are disjoint.
for (const name of ['above', 'below']) {
  const entry = entries.find((e) => e.name === name);
  if (!entry) continue;
  const gap = name === 'above' ? entry.box[0] - yours[1] : yours[0] - entry.box[1];
  check(gap >= 10, `${name} leaves a visible gap`, `${gap}px`);
}

// Nothing should spill outside the drawn axis.
for (const entry of entries) {
  check(
    entry.box[0] >= 30 && entry.box[1] <= 206,
    `${entry.name} stays on the axis`,
    `[${entry.box}]`,
  );
}

console.log(`\n${failures === 0 ? 'diagrams depict what they claim' : `${failures} problem(s)`}`);
process.exit(failures === 0 ? 0 : 1);
