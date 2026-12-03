// The vault is the only thing standing between the record and anyone who
// reads this browser's storage, so it gets tested rather than assumed.
// WebCrypto is the same implementation in Node as in the browser.
//
// Run: node scripts/check-vault.mjs

import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
const vault = await import(join(here, '..', 'web', 'vault.js'));

let failures = 0;
const check = (ok, label, detail) => {
  console.log(`  ${ok ? 'ok   ' : 'FAIL '} ${label}${ok || !detail ? '' : ` -- ${detail}`}`);
  if (!ok) failures += 1;
};

const record = {
  rounds: [{ me: 'Gareth', friends: [{ name: 'Dave', answered: { relation: 'above' } }] }],
  pending: [],
  myName: 'Gareth',
};

console.log('sealing and opening');
const made = await vault.create('correct horse battery staple');
const sealed = await vault.seal(made, record);
// Search the decoded bytes, not the base64. Base64 hides a plaintext string
// from a substring search, so checking the encoded form would pass even if
// nothing were encrypted at all.
const decoded = Buffer.from(sealed.ct, 'base64').toString('latin1');
check(
  !decoded.includes('Gareth') && !decoded.includes('Dave') && !decoded.includes('rounds'),
  'the stored bytes contain no plaintext',
  decoded.slice(0, 80),
);
check(typeof sealed.salt === 'string', 'the salt is stored so the key can be re-derived');
check(sealed.iterations >= 310_000, 'the iteration count is stored', String(sealed.iterations));

let contents = null;
let opening = '';
try {
  ({ contents } = await vault.unlock('correct horse battery staple', sealed));
} catch (error) {
  opening = error.message;
}
check(
  contents !== null && JSON.stringify(contents) === JSON.stringify(record),
  'the record comes back identical',
  opening,
);

console.log('\nrefusals');
try {
  await vault.unlock('wrong passphrase', sealed);
  check(false, 'a wrong passphrase is refused');
} catch (error) {
  check(/wrong passphrase/i.test(error.message), 'a wrong passphrase is refused', error.message);
}

// GCM authenticates, so a flipped bit must fail rather than decrypt to rubbish.
let detected = 0;
const attempts = 24;
for (let index = 0; index < attempts; index += 1) {
  const bytes = Buffer.from(sealed.ct, 'base64');
  bytes[index % bytes.length] ^= 1 << (index % 8);
  const tampered = { ...sealed, ct: bytes.toString('base64') };
  try {
    await vault.unlock('correct horse battery staple', tampered);
  } catch {
    detected += 1;
  }
}
check(detected === attempts, 'every tampered ciphertext is rejected', `${detected}/${attempts}`);

console.log('\nfreshness');
const again = await vault.seal(made, record);
check(again.iv !== sealed.iv, 'each sealing uses a fresh nonce');
check(again.ct !== sealed.ct, 'identical records seal to different ciphertext');

const other = await vault.create('correct horse battery staple');
check(other.salt !== made.salt, 'each vault uses a fresh salt');

console.log('\nversioning');
// A refusal is not enough on its own. The page has to tell this failure apart
// from a wrong passphrase, because no passphrase will ever get past it and the
// only control that clears the record sits behind a successful unlock. It also
// has to carry the version that wrote the record, which is what a reader for
// that shape would key on.
try {
  await vault.unlock('correct horse battery staple', { ...sealed, v: 99 });
  check(false, 'an unknown record version is refused');
} catch (error) {
  check(
    error instanceof vault.VaultVersionError,
    'an unknown record version is refused by its own error type',
    error.name,
  );
  check(error.stored === 99, 'and carries the version that wrote it', String(error.stored));
  check(
    /version 99/.test(error.message) && /version 1/.test(error.message),
    'and names both versions',
    error.message,
  );
}

// A wrong passphrase must not look like a version problem, or the page would
// offer to erase a record that was about to open.
try {
  await vault.unlock('not the passphrase', sealed);
  check(false, 'a wrong passphrase is refused');
} catch (error) {
  check(
    !(error instanceof vault.VaultVersionError),
    'a wrong passphrase is not reported as a version problem',
    error.message,
  );
}

console.log('\nwork factor');
// The count is read back from storage beside the version, and seal() carries
// whatever unlock() accepted into every later save. So a record claiming one
// round of stretching must be refused rather than quietly adopted, and one
// claiming a billion must be refused rather than wedging the unlock.
for (const [iterations, what] of [
  [1, 'far too little stretching'],
  [1_000_000_000, 'implausibly much stretching'],
  [0, 'no stretching at all'],
  ['310000', 'a count that is not a number'],
]) {
  try {
    await vault.unlock('correct horse battery staple', { ...sealed, iterations });
    check(false, `${what} is refused`);
  } catch (error) {
    check(/implausible/i.test(error.message), `${what} is refused`, error.message);
  }
}
// The count a record was actually written with still opens it.
const reopened = await vault.unlock('correct horse battery staple', sealed);
check(reopened.contents.rounds.length === record.rounds.length, 'an honest record still opens');

console.log(`\n${failures === 0 ? 'vault holds' : `${failures} problem(s)`}`);
process.exit(failures === 0 ? 0 : 1);
