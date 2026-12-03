// Encryption of everything this browser keeps.
//
// Local storage is plain text and readable by any script on the origin, so the
// record of who values you how sits there in the clear unless something wraps
// it. This wraps it with AES-GCM under a key stretched from a passphrase.
//
// The browser's own implementation is used rather than anything added to the
// WebAssembly module: it is reviewed by the vendor, it costs no bytes, and the
// key material never becomes a JavaScript value that could be read back.
//
// What this protects: the record at rest, against someone reading the disk or
// the storage of a browser profile they got to later.
// What it does not: a session that is already unlocked, a keylogger, or anyone
// who can run script on this origin while the key is in memory.

export const VERSION = 1;

/**
 * A record this build cannot read, carrying the version that wrote it.
 *
 * Separate from the other failures because it is the only one where the
 * passphrase is irrelevant and retrying is pointless. The caller needs to tell
 * it apart to offer anything useful, and the stored version is what a reader
 * for that shape would key on.
 */
export class VaultVersionError extends Error {
  constructor(stored) {
    super(
      `This saved data was written by version ${stored} of Bracket, and this `
      + `page reads version ${VERSION}. The passphrase is not the problem.`,
    );
    this.name = 'VaultVersionError';
    this.stored = stored;
  }
}

// OWASP's floor for PBKDF2-SHA256. Paid once per unlock, not per save.
const ITERATIONS = 310_000;
// A record carries the count it was written with, so an older record still
// opens. It is read from storage, though, so it is bounded on both sides: far
// below and the stretch is worthless, far above and deriveKey blocks for
// minutes with no way to stop it.
const MIN_ITERATIONS = 100_000;
const MAX_ITERATIONS = 2_000_000;
const SALT_BYTES = 16;
const IV_BYTES = 12;

const encoder = new TextEncoder();
const decoder = new TextDecoder();

function toBase64(bytes) {
  let binary = '';
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

function fromBase64(text) {
  const binary = atob(text);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return bytes;
}

/**
 * Stretches a passphrase into an AES key.
 *
 * `extractable: false` means the key cannot be read back out into script, so
 * an injected script can use it while the page is open but cannot carry it
 * away for later.
 */
async function deriveKey(passphrase, salt, iterations) {
  const base = await crypto.subtle.importKey(
    'raw',
    encoder.encode(passphrase),
    'PBKDF2',
    false,
    ['deriveKey'],
  );
  return crypto.subtle.deriveKey(
    { name: 'PBKDF2', salt, iterations, hash: 'SHA-256' },
    base,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt'],
  );
}

/** A fresh vault: new salt, key derived, nothing stored yet. */
export async function create(passphrase) {
  const salt = crypto.getRandomValues(new Uint8Array(SALT_BYTES));
  const key = await deriveKey(passphrase, salt, ITERATIONS);
  return { key, salt: toBase64(salt), iterations: ITERATIONS };
}

/**
 * Re-derives the key for an existing vault and proves the passphrase by
 * decrypting. A wrong passphrase fails authentication rather than yielding
 * plausible rubbish, because GCM authenticates.
 */
export async function unlock(passphrase, record) {
  if (record.v !== VERSION) {
    throw new VaultVersionError(record.v);
  }
  if (
    !Number.isInteger(record.iterations) ||
    record.iterations < MIN_ITERATIONS ||
    record.iterations > MAX_ITERATIONS
  ) {
    throw new Error('This record states an implausible amount of key stretching.');
  }
  const key = await deriveKey(
    passphrase,
    fromBase64(record.salt),
    record.iterations,
  );
  const contents = await open(key, record);
  return { vault: { key, salt: record.salt, iterations: record.iterations }, contents };
}

export async function seal(vault, value) {
  const iv = crypto.getRandomValues(new Uint8Array(IV_BYTES));
  const ciphertext = await crypto.subtle.encrypt(
    { name: 'AES-GCM', iv },
    vault.key,
    encoder.encode(JSON.stringify(value)),
  );
  return {
    v: VERSION,
    salt: vault.salt,
    iterations: vault.iterations,
    iv: toBase64(iv),
    ct: toBase64(new Uint8Array(ciphertext)),
  };
}

export async function open(key, record) {
  let plain;
  try {
    plain = await crypto.subtle.decrypt(
      { name: 'AES-GCM', iv: fromBase64(record.iv) },
      key,
      fromBase64(record.ct),
    );
  } catch {
    throw new Error('Wrong passphrase.');
  }
  return JSON.parse(decoder.decode(plain));
}
