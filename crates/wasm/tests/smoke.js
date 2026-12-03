// Drives both legs through the real wasm bindings, the same functions the page
// calls, and checks the JSON shapes the page relies on.
// Built by scripts/check-wasm.sh into a scratch directory, because the
// browser target cannot be required from Node.
const path = require('node:path');
const w = require(process.env.WASM_PKG || path.join(__dirname, '..', '..', '..', 'target', 'pkg-node', 'bracket_wasm.js'));

let failures = 0;
function check(label, condition, detail) {
  if (condition) {
    console.log(`  ok    ${label}`);
  } else {
    failures += 1;
    console.log(`  FAIL  ${label}${detail ? ` -- ${detail}` : ''}`);
  }
}

console.log('axis');
const axis = JSON.parse(w.axis());
check('band count is 254', axis.bands === 254, `got ${axis.bands}`);
check('max width is 17', axis.maxWidth === 17, `got ${axis.maxWidth}`);
check('table has one row per band', axis.table.length === 254, `got ${axis.table.length}`);
check('floor is 30000', Math.round(axis.floor) === 30000, `got ${axis.floor}`);
check('ceiling is 2000000', Math.round(axis.ceiling) === 2000000, `got ${axis.ceiling}`);
check('bands are contiguous',
  axis.table.every((b, i) => i === 0 || Math.abs(b.lo - axis.table[i - 1].hi) <= 1));
console.log(`  band 1: ${axis.table[0].lo}-${axis.table[0].hi}`);
console.log(`  band 32: ${axis.table[31].lo}-${axis.table[31].hi}`);
console.log(`  band 64: ${axis.table[63].lo}-${axis.table[63].hi}`);

console.log('\ncurrency');
check('the axis offers currencies', Array.isArray(axis.currencies) && axis.currencies.includes('GBP'),
  JSON.stringify(axis.currencies));
try { w.openRound(20, 24, 'Gareth', 'XYZ'); check('an unknown currency is refused', false); }
catch (e) { check('an unknown currency is refused', /not one of the currencies/.test(e.message), e.message); }
{
  const r = JSON.parse(w.openRound(20, 24, 'Gareth', 'EUR'));
  check('the round keeps its currency', r.currency === 'EUR', r.currency);
  check('a reload keeps it', JSON.parse(w.roundSummary(r.state)).currency === 'EUR');
  const seen = JSON.parse(w.inspectInvite(w.inviteFor(r.state, 'Dave')));
  check('the invite carries it to the answerer', seen.currency === 'EUR', seen.currency);
}

console.log('\nwidth cap');
try { w.openRound(10, 40, 'Gareth', 'GBP'); check('an over-wide range is refused', false); }
catch (e) { check('an over-wide range is refused', /at most 17 bands/.test(e.message), e.message); }

// --- both legs, for each relation we can force ---------------------------
const cases = [
  ['above',        [10, 14], [20, 24]],
  ['below',        [20, 24], [10, 14]],
  ['brackets',     [20, 22], [18, 25]],
  ['inside',       [18, 25], [20, 22]],
  ['covers_upper', [20, 24], [22, 27]],
  ['covers_lower', [20, 24], [17, 22]],
  ['identical',    [30, 33], [30, 33]],
];

console.log('\nround trip: invite out, reply back');
for (const [label, mine, theirs] of cases) {
  const opened = JSON.parse(w.openRound(mine[0], mine[1], 'Gareth', 'GBP'));
  const invite = w.inviteFor(opened.state, 'Dave');
  check(`${label}: leg of the invite`, w.legOf(invite) === 'invite');

  const seen = JSON.parse(w.inspectInvite(invite));
  check(`${label}: invite names the asker`, seen.asker === 'Gareth', seen.asker);
  check(`${label}: invite names the recipient`, seen.invitee === 'Dave', seen.invitee);
  // The recipient keys a queued question on this, so two copies of one invite
  // must agree and two different rounds must not.
  check(`${label}: invite carries its round id`,
    /^[0-9a-f]{16}$/.test(seen.round), seen.round);
  check(`${label}: a reissued invite keeps the same round`,
    JSON.parse(w.inspectInvite(w.inviteFor(opened.state, 'Dave'))).round === seen.round);

  const answered = JSON.parse(w.answerInvite(invite, theirs[0], theirs[1]));
  check(`${label}: answerer is told who asked`, answered.asker === 'Gareth', answered.asker);
  check(`${label}: leg of the reply`, w.legOf(answered.reply) === 'response');

  const read = JSON.parse(w.readReply(opened.state, answered.reply));
  const expected = label === 'identical' ? 'brackets' : label;
  check(`${label}: asker reads "${read.relation}"`, read.relation === expected,
    `expected ${expected}`);
  check(`${label}: nothing is handed back to send`, read.result === undefined);
  check(`${label}: the answerer is given no state to keep`,
    answered.pending === undefined);
  // The answerer does not name themselves: the reply carries back the label
  // the asker put on the invite, so attribution needs no reconciliation.
  check(`${label}: reply is attributed to the invited name`,
    read.responder === 'Dave', read.responder);
  check(`${label}: the recipient label is not handed to the answerer`,
    answered.as === undefined);
}

console.log('\nlink sizes');
const longName = 'W'.repeat(48);
const sized = JSON.parse(w.openRound(20, 24, longName, 'GBP'));
const sizedInvite = w.inviteFor(sized.state, longName);
const reply = JSON.parse(w.answerInvite(sizedInvite, 30, 33));
JSON.parse(w.readReply(sized.state, reply.reply));
for (const [label, frag, limit] of [
  ['invite with longest names', sizedInvite, 8000],
  ['reply', reply.reply, 8000],
]) {
  check(`${label} fragment is ${frag.length} chars, under ${limit}`, frag.length <= limit);
}

console.log('\nnames');
check('the asker name is kept on the round', JSON.parse(w.roundSummary(sized.state)).me === longName);
for (const [bad, why] of [['', 'empty'], ['   ', 'blank'], ['a'.repeat(49), 'too long'], ['Dave\nSarah', 'newline']]) {
  try { w.openRound(20, 24, bad, 'GBP'); check(`a ${why} name is refused`, false); }
  catch (e) { check(`a ${why} name is refused`, true); }
}
check('a name is trimmed', JSON.parse(w.roundSummary(JSON.parse(w.openRound(20, 24, '  Gareth  ', 'GBP')).state)).me === 'Gareth');
check('a non-ascii name survives',
  JSON.parse(w.roundSummary(JSON.parse(w.openRound(20, 24, 'Zoë Müller', 'GBP')).state)).me === 'Zoë Müller');

// Mirrors exactly what the page keeps in local storage. The invite link used
// to be built inside a click handler and shown once; re-rendering the list
// destroyed it and the user had nothing to send. It now lives in the stored
// record, so the check is that a reload still has it.
console.log('\ninvite links survive a reload');
{
  const opened = JSON.parse(w.openRound(20, 24, 'Gareth', 'GBP'));
  let store = { rounds: [{ state: opened.state, me: opened.me, friends: [] }] };

  for (const friend of ['Dave', 'Sarah', 'Priya']) {
    const all = JSON.parse(JSON.stringify(store));      // as if reloaded
    all.rounds[0].friends.push({
      name: friend,
      link: w.inviteFor(all.rounds[0].state, friend),
      answered: null,
    });
    store = JSON.parse(JSON.stringify(all));            // as if saved
  }

  const reloaded = JSON.parse(JSON.stringify(store));
  check('every invited friend has a link after a reload',
    reloaded.rounds[0].friends.every((f) => typeof f.link === 'string' && f.link.length > 1000),
    JSON.stringify(reloaded.rounds[0].friends.map((f) => [f.name, (f.link || '').length])));
  check('links are distinct per friend',
    new Set(reloaded.rounds[0].friends.map((f) => f.link)).size === 3);

  // Each stored link must still be answerable, which is the whole point of
  // keeping it rather than regenerating.
  let answerable = 0;
  for (const friend of reloaded.rounds[0].friends) {
    const seen = JSON.parse(w.inspectInvite(friend.link));
    if (seen.invitee !== friend.name) continue;
    const reply = JSON.parse(w.answerInvite(friend.link, 30, 33));
    const read = JSON.parse(w.readReply(reloaded.rounds[0].state, reply.reply));
    if (read.responder === friend.name) answerable += 1;
  }
  check('every stored link is still answerable and attributed', answerable === 3,
    `${answerable} of 3`);
}

console.log('\nrefusals');
try { w.readReply(sized.state, sizedInvite); check('an invite is not read as a reply', false); }
catch (e) { check('an invite is not read as a reply', /not a reply/.test(e.message), e.message); }

const other = JSON.parse(w.openRound(20, 24, 'Someone else', 'GBP'));
try { w.readReply(other.state, reply.reply); check('a reply from another round is refused', false); }
catch (e) { check('a reply from another round is refused', /different round/.test(e.message), e.message); }

const closed = w.closeRound(sized.state);
try { w.readReply(closed, reply.reply); check('a closed round cannot read a reply', false); }
catch (e) { check('a closed round cannot read a reply', /closed/.test(e.message), e.message); }
check('a closed round reports itself closed', JSON.parse(w.roundSummary(closed)).open === false);

// A round saved before the state carried a version still opens, and opening it
// is what moves it forward. Losing these would destroy the only copy of the key
// that reads each round's replies.
{
  const current = Buffer.from(sized.state, 'base64url');
  const older = current.subarray(1).toString('base64url');

  check('a round saved by the previous build still reads', (() => {
    try { return JSON.parse(w.roundSummary(older)).me === longName; }
    catch { return false; }
  })());

  const migrated = w.upgradeRound(older);
  check('reading it migrates it to the current layout', migrated === sized.state, migrated);
  check('and migrating again changes nothing', w.upgradeRound(migrated) === migrated);
  check('a round already current is returned unchanged', w.upgradeRound(sized.state) === sized.state);
}

// A round saved by another build is still the owner's round, and the key that
// reads its replies is still in it. The page can only say so if the boundary
// tells it apart from a damaged blob.
{
  const bytes = Buffer.from(sized.state, 'base64url');
  bytes[0] = bytes[0] + 1;
  // Not readable as the pre-version layout either: at those offsets the
  // currency field lands on a band endpoint that is not a currency tag.
  const fromElsewhere = bytes.toString('base64url');
  let versionError = '';
  try { w.roundSummary(fromElsewhere); }
  catch (error) { versionError = String(error.message || error); }
  check('a round from another version is refused', versionError !== '');
  check(
    'and is not called damage',
    /different version/.test(versionError) && !/damaged/.test(versionError),
    versionError,
  );

  const truncated = Buffer.from(sized.state, 'base64url').subarray(0, 6).toString('base64url');
  let shapeError = '';
  try { w.roundSummary(truncated); }
  catch (error) { shapeError = String(error.message || error); }
  check('a round of the wrong shape is called damage', /damaged/.test(shapeError), shapeError);
}
try { w.inviteFor(closed, 'Dave'); check('a closed round cannot issue invites', false); }
catch (e) { check('a closed round cannot issue invites', /closed/.test(e.message), e.message); }

const damaged = sizedInvite.slice(0, -4) + 'AAAA';
try { w.legOf(damaged); check('a damaged link is reported as damaged', false); }
catch (e) { check('a damaged link is reported as damaged', /damaged|does not look/.test(e.message), e.message); }

try { w.legOf('https://example.test/app/#' + sizedInvite); check('a whole pasted URL works', true); }
catch (e) { check('a whole pasted URL works', false, e.message); }

console.log(`\n${failures === 0 ? 'ALL CHECKS PASSED' : failures + ' CHECK(S) FAILED'}`);
process.exit(failures === 0 ? 0 : 1);
