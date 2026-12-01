// Filing a reply against the wrong friend reads exactly like filing it
// against the right one, so the decision gets tested rather than eyeballed.
//
// Run: node scripts/check-filing.mjs

import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const { fileAnswer, fileInvite, recordAnswer } = await import(
  join(here, '..', 'web', 'filing.js'),
);

let failures = 0;
const check = (ok, label, detail) => {
  console.log(`  ${ok ? 'ok   ' : 'FAIL '} ${label}${ok || !detail ? '' : ` -- ${detail}`}`);
  if (!ok) failures += 1;
};

const waiting = () => [
  { name: 'Dave', link: 'DAVE-LINK', answered: null },
  { name: 'Sarah', link: 'SARAH-LINK', answered: null },
  { name: 'Priya', link: 'PRIYA-LINK', answered: null },
];

console.log('filing a first answer');
{
  const { state, friends } = fileAnswer(waiting(), 'Dave', 'above', 'aaaa', 1);
  check(state === 'filed', 'reports it was filed', state);
  check(friends.find((f) => f.name === 'Dave').answered.relation === 'above',
    "lands on Dave's row");
  check(friends.filter((f) => f.answered).length === 1, 'nobody else was touched');
  check(friends.find((f) => f.name === 'Dave').link === undefined,
    'the spent invite link is dropped');
  check(friends.find((f) => f.name === 'Sarah').link === 'SARAH-LINK',
    "Sarah's link is untouched");
  check(friends.length === 3, 'no row was added');
}

console.log('\nopening the same link twice');
{
  const once = fileAnswer(waiting(), 'Dave', 'above', 'aaaa', 1);
  const twice = fileAnswer(once.friends, 'Dave', 'above', 'aaaa', 2);
  check(twice.state === 'duplicate', 'reports a duplicate', twice.state);
  check(twice.friends.length === 3, 'no second row appears', String(twice.friends.length));
  check(twice.friends.filter((f) => f.answered).length === 1,
    'still exactly one answer');
  check(twice.friends.find((f) => f.name === 'Dave').answered.at === 1,
    'the original timestamp is kept');
  check(twice.friends.find((f) => f.name === 'Sarah').answered == null,
    'Sarah did not acquire an answer');
}

console.log('\nthe bug this replaced: a second open must not land on the next person');
{
  // The old code matched "the first friend still waiting" when the name had
  // already answered. That quietly recorded Dave against Sarah.
  const once = fileAnswer(waiting(), 'Dave', 'above', 'aaaa', 1);
  const twice = fileAnswer(once.friends, 'Dave', 'above', 'aaaa', 2);
  check(twice.friends.find((f) => f.name === 'Sarah').answered == null,
    "Dave's reply never reaches Sarah");
  check(twice.friends.find((f) => f.name === 'Priya').answered == null,
    "Dave's reply never reaches Priya");
}

console.log('\na friend answering again');
{
  const once = fileAnswer(waiting(), 'Dave', 'above', 'aaaa', 1);
  const again = fileAnswer(once.friends, 'Dave', 'below', 'bbbb', 2);
  check(again.state === 'replaced', 'reports a replacement', again.state);
  check(again.friends.length === 3, 'no row was added');
  check(again.friends.find((f) => f.name === 'Dave').answered.relation === 'below',
    'the newer answer wins');
  check(again.friends.find((f) => f.name === 'Dave').answered.at === 2,
    'the newer timestamp wins');
}

console.log('\nsomeone not on the list');
{
  const { state, friends } = fileAnswer(waiting(), 'Tom', 'inside', 'cccc', 1);
  check(state === 'filed', 'is filed rather than discarded', state);
  check(friends.length === 4, 'a row is added for them', String(friends.length));
  check(friends.find((f) => f.name === 'Tom').answered.relation === 'inside',
    'under the name they used');
  check(friends.filter((f) => f.answered).length === 1, 'nobody else was touched');
}

console.log('\nthe caller is not surprised');
{
  const before = waiting();
  const snapshot = JSON.stringify(before);
  fileAnswer(before, 'Dave', 'above', 'aaaa', 1);
  check(JSON.stringify(before) === snapshot, 'the input list is left alone');

  const { friends } = fileAnswer([], 'Dave', 'above', 'aaaa', 1);
  check(friends.length === 1, 'an empty round still accepts an answer');
  const fromNothing = fileAnswer(undefined, 'Dave', 'above', 'aaaa', 1);
  check(fromNothing.friends.length === 1, 'a missing list is treated as empty');
}

console.log('\nan invite waits until it is answered');
{
  const first = fileInvite([], 'r1', 'Gareth', 'INVITE-1', 10);
  check(first.state === 'new', 'a question just seen is new', first.state);
  check(first.inbox.length === 1, 'it is queued');
  check(first.inbox[0].invite === 'INVITE-1', 'the invite is kept so it can be answered later');
  check(first.inbox[0].reply === undefined, 'nothing has been answered yet');
}

console.log('\nopening the same invite twice');
{
  const once = fileInvite([], 'r1', 'Gareth', 'INVITE-1', 10);
  // A regenerated link for the same question is a different payload.
  const twice = fileInvite(once.inbox, 'r1', 'Gareth', 'INVITE-1-REISSUED', 20);
  check(twice.state === 'waiting', 'reports it is already waiting', twice.state);
  check(twice.inbox.length === 1, 'it does not queue twice', String(twice.inbox.length));
  check(twice.inbox[0].seenAt === 10, 'the first sighting stands');
}

console.log('\na different question from the same person');
{
  const once = fileInvite([], 'r1', 'Gareth', 'INVITE-1', 10);
  const other = fileInvite(once.inbox, 'r2', 'Gareth', 'INVITE-2', 20);
  check(other.state === 'new', 'a new round is a new question', other.state);
  check(other.inbox.length === 2, 'both wait', String(other.inbox.length));
  check(other.inbox[0].round === 'r2', 'the newest is first');
}

console.log('\nanswering a waiting question');
{
  const waiting = fileInvite([], 'r1', 'Gareth', 'INVITE-1', 10).inbox;
  const after = recordAnswer(waiting, 'r1', 'Gareth', 'REPLY-1', 30);
  check(after.length === 1, 'it stays one entry', String(after.length));
  check(after[0].reply === 'REPLY-1', 'the reply is kept so it can be copied again');
  check(after[0].invite === undefined, 'the spent invite is dropped');
  check(after[0].answeredAt === 30, 'the answer time is recorded');

  const reopened = fileInvite(after, 'r1', 'Gareth', 'INVITE-1', 40);
  check(reopened.state === 'answered', 'reopening an answered invite says so', reopened.state);
  check(reopened.inbox.length === 1, 'and does not queue it again');
}

console.log('\nanswering without having queued it');
{
  const after = recordAnswer([], 'r1', 'Gareth', 'REPLY-1', 30);
  check(after.length === 1, 'the answer is still recorded', String(after.length));
  check(after[0].reply === 'REPLY-1', 'with the reply');
}

console.log('\nthe caller is not surprised, again');
{
  const before = fileInvite([], 'r1', 'Gareth', 'INVITE-1', 10).inbox;
  const snapshot = JSON.stringify(before);
  fileInvite(before, 'r2', 'Gareth', 'INVITE-2', 20);
  recordAnswer(before, 'r1', 'Gareth', 'REPLY-1', 30);
  check(JSON.stringify(before) === snapshot, 'neither call mutates its input');
  check(fileInvite(undefined, 'r1', 'G', 'I', 1).inbox.length === 1,
    'a missing inbox is treated as empty');
}

console.log(`\n${failures === 0 ? 'replies and invites file where they belong' : `${failures} problem(s)`}`);
process.exit(failures === 0 ? 0 : 1);
