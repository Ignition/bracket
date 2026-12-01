// Deciding what a newly-read reply does to a round's list of friends.
//
// Kept apart from the page because it is the one piece of this that can be
// wrong in a way nobody notices: a reply filed against the wrong person reads
// exactly like a reply filed against the right one.

/**
 * Files an answer against the friend it came from.
 *
 * Keyed on the invited name, never on position. One invite goes to one friend,
 * so the name is the identity. Matching "the first friend still waiting"
 * would record Dave's answer against Sarah the second time his link was
 * opened, which is worse than a duplicate because it looks correct.
 *
 * `mark` is a fingerprint of the reply payload. It separates re-opening the
 * same link, which should change nothing, from a friend genuinely answering a
 * second time, which should replace what they said before.
 *
 * Returns the outcome and a new list; the input is not modified.
 *
 * @param {Array} friends      the round's friends, each possibly answered
 * @param {string} responder   the name the reply carries
 * @param {string} relation    the six-way relation read from the reply
 * @param {string} mark        fingerprint of the reply payload
 * @param {number} at          when it was read
 * @returns {{state: 'filed'|'replaced'|'duplicate', friends: Array}}
 */
export function fileAnswer(friends, responder, relation, mark, at) {
  const list = (friends || []).map((friend) => ({ ...friend }));
  const existing = list.find((friend) => friend.name === responder);

  if (existing?.answered?.mark === mark) {
    return { state: 'duplicate', friends: list };
  }

  const record = { relation, at, mark };

  if (existing) {
    const state = existing.answered ? 'replaced' : 'filed';
    existing.answered = record;
    delete existing.link; // spent, and several thousand characters
    return { state, friends: list };
  }

  // Someone answered who was never invited by that name: a forwarded link, or
  // a friend the asker removed. Keep the answer rather than discard it, and
  // let the name they used stand.
  list.push({ name: responder, answered: record });
  return { state: 'filed', friends: list };
}

/**
 * Records that an invite was opened, so it can be answered later.
 *
 * Opening an invite and not answering it used to lose it: the only copy was
 * the link in whatever message it arrived in. Keeping it means a question can
 * wait, rather than being something you had to deal with the moment it came.
 *
 * Keyed on the round, because the round is the question. A second copy of one
 * invite must not queue twice; a different round from the same person is a
 * different question and must.
 *
 * Returns the outcome and a new list; the input is not modified.
 *
 * @param {Array} inbox   questions already seen
 * @param {string} round  the round the invite belongs to
 * @param {string} asker  who is asking, as they named themselves
 * @param {string} invite the invite payload, kept so it can be answered later
 * @param {number} at     when it was first seen
 * @returns {{state: 'new'|'waiting'|'answered', inbox: Array}}
 */
export function fileInvite(inbox, round, asker, invite, at) {
  const list = (inbox || []).map((entry) => ({ ...entry }));
  const existing = list.find((entry) => entry.round === round);

  if (existing?.reply) return { state: 'answered', inbox: list };
  if (existing) return { state: 'waiting', inbox: list };

  list.unshift({ round, asker, invite, seenAt: at });
  return { state: 'new', inbox: list };
}

/**
 * Replaces a waiting question with the answer given to it.
 *
 * The invite is dropped once answered: it is the larger of the two payloads
 * and there is nothing left to do with it. The reply is kept, because
 * answering again is not the same as sending again.
 */
export function recordAnswer(inbox, round, asker, reply, at) {
  const list = (inbox || []).map((entry) => ({ ...entry }));
  const existing = list.find((entry) => entry.round === round);
  const record = { round, asker, reply, answeredAt: at };

  if (existing) {
    Object.assign(existing, record);
    delete existing.invite;
    delete existing.seenAt;
    return list;
  }
  list.unshift(record);
  return list;
}
