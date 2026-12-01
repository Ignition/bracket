// Keeping a pair of band endpoints in order and inside the width cap.
//
// Pulled out of the picker because it is the part with branches worth
// enumerating, and the picker itself cannot be tested without a browser. The
// rule it enforces is the one the crate also enforces: a range spans at most
// `maxWidth` bands. Doing it here means the interface never offers a range
// that would be refused, so there is no error to recover from.

/**
 * Settle a dragged pair of endpoints.
 *
 * `moved` names the handle the reader is holding, and that one keeps its
 * value: the other gives way. Returns the pair to display, always ordered,
 * always on the axis, never wider than the cap.
 */
export function settle(bottom, top, moved, { bands, maxWidth }) {
  let lo = Math.round(bottom);
  let hi = Math.round(top);

  // They may not cross. Whichever is not being held collapses onto the other.
  if (lo > hi) {
    if (moved === 'hi') lo = hi;
    else hi = lo;
  }

  // They may not be further apart than a range is allowed to be.
  if (hi - lo + 1 > maxWidth) {
    if (moved === 'hi') lo = hi - maxWidth + 1;
    else hi = lo + maxWidth - 1;
  }

  // Pushing can land an endpoint off the axis, at either end. Clamping only
  // ever brings the pair closer together, so the cap still holds afterwards.
  lo = Math.min(Math.max(lo, 1), bands);
  hi = Math.min(Math.max(hi, 1), bands);
  if (lo > hi) lo = hi;

  return { lo, hi };
}
