// The picker's clamp, exhausted.
//
// Two handles on one rail, and the rule is that the one being held stays put
// while the other gives way, so a range the crate would refuse is never shown.
// Every starting pair and either handle is a small enough domain to enumerate
// outright, so this is a proof rather than a sample.
//
// Run: node scripts/check-interval.mjs

import { settle } from '../web/interval.js';

let failures = 0;
function check(ok, label, detail) {
  if (ok) {
    console.log(`  ok    ${label}`);
  } else {
    failures += 1;
    console.log(`  FAIL  ${label}${detail ? ` -- ${detail}` : ''}`);
  }
}

/** Every pair and either handle, against the invariants the picker promises. */
function exhaust(bands, maxWidth) {
  let ordered = 0;
  let onAxis = 0;
  let capped = 0;
  let held = 0;
  let total = 0;

  for (let a = 1; a <= bands; a += 1) {
    for (let b = 1; b <= bands; b += 1) {
      for (const moved of ['lo', 'hi']) {
        total += 1;
        const { lo, hi } = settle(a, b, moved, { bands, maxWidth });
        if (lo <= hi) ordered += 1;
        if (lo >= 1 && hi <= bands) onAxis += 1;
        if (hi - lo + 1 <= maxWidth) capped += 1;

        // The handle being held keeps its value, except where the axis itself
        // stops it: dragging the top below band one cannot be honoured.
        const wanted = moved === 'hi' ? Math.min(Math.max(b, 1), bands) : Math.min(Math.max(a, 1), bands);
        const got = moved === 'hi' ? hi : lo;
        if (got === wanted) held += 1;
      }
    }
  }

  check(ordered === total, `${bands} bands: the pair is always ordered`, `${ordered}/${total}`);
  check(onAxis === total, `${bands} bands: both ends stay on the axis`, `${onAxis}/${total}`);
  check(capped === total, `${bands} bands: never wider than ${maxWidth}`, `${capped}/${total}`);
  check(held === total, `${bands} bands: the held handle keeps its value`, `${held}/${total}`);
}

console.log('the real axis');
exhaust(254, 17);

console.log('\na narrow axis, where the cap and the edges collide');
exhaust(20, 17);
exhaust(5, 17);
exhaust(3, 1);

console.log('\nwhich end gives way');
check(settle(1, 254, 'hi', { bands: 254, maxWidth: 17 }).lo === 238,
  'dragging the top pulls the bottom up behind it',
  JSON.stringify(settle(1, 254, 'hi', { bands: 254, maxWidth: 17 })));
check(settle(1, 254, 'lo', { bands: 254, maxWidth: 17 }).hi === 17,
  'dragging the bottom pushes the top down ahead of it',
  JSON.stringify(settle(1, 254, 'lo', { bands: 254, maxWidth: 17 })));
check(settle(100, 90, 'hi', { bands: 254, maxWidth: 17 }).lo === 90,
  'a crossing drag collapses the other end onto it',
  JSON.stringify(settle(100, 90, 'hi', { bands: 254, maxWidth: 17 })));
check(settle(120, 125, 'lo', { bands: 254, maxWidth: 17 }).hi === 125,
  'a pair already inside the cap is left alone',
  JSON.stringify(settle(120, 125, 'lo', { bands: 254, maxWidth: 17 })));

console.log(`\n${failures === 0 ? 'the interval holds' : `${failures} problem(s)`}`);
process.exit(failures === 0 ? 0 : 1);
