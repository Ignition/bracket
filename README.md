# Bracket

Find out whether a friend values you above or below where you value yourself,
without either of you learning the other's numbers.

You pick a pay range. Your friend picks one for you, blind, having never seen
yours. You are then told only how the two ranges sit relative to each other:
above, below, bracketing, inside, or overlapping at one end. Never by how
much. Your friend learns nothing, because the reply they produce is readable
only by you.

## Using it

Everything happens in your browser. The two messages are links, so you can
play both parts yourself; use a second profile or a private window for the
friend's side, because each side keeps its own state in local storage.

1. **As yourself.** Choose a passphrase; everything this browser keeps is
   encrypted with it. Press *Ask your friends*, give your name and range, and
   open the round. Name a friend and press *Add* for their own link, which is
   how replies get attributed.
2. **As your friend**, in the other profile: open that link. It says who is
   asking, and the question is queued, so you can close the tab and come back
   to it. Pick what you think they are worth, press *Answer*, copy the reply.
3. **As yourself** again: open the reply. It files the answer against that
   friend and shows how their range sits against yours. Opening the same link
   twice changes nothing.

*Stored data*, at the bottom of the list, shows what this browser holds and
erases it.

Only you see the answers. Nothing goes back to your friends, so telling them
what they said is a conversation rather than a feature.

## Known limits

- **Nobody is authenticated.** Names are labels: anyone holding an invite link
  can answer under any name.
- **No passphrase recovery, and no import.** Lose the passphrase and the record
  is gone. Stored data can be copied out, but nothing reads it back in.
- **The reply carries the four comparisons, not just the relation.** Deriving
  one from the other needs a multiplication additive encryption does not have,
  so each answer narrows your range by more than the relation alone would.
  That is why one question per round.
- **Two of the eleven bit-proof sabotages survive.** Both drop something from
  the challenge hash that the hash still covers by another route, since
  verification derives each commitment from the ciphertext and the key. They
  are the same check reached differently rather than a gap. `mutate` reports a
  survivor without failing.
- **The page itself is not tested.** The Rust is, and the WebAssembly boundary
  is, but nothing drives the interface.
- **Long links are unmeasured.** An invite reaches 6,338 characters; whether
  WhatsApp, Signal and Gmail carry one intact is untested, and it is the one
  measurement that could still force the resolution back down.
- **The currency is visible on the invite.** It discloses locale, not pay, and
  the answerer needs it to answer in the right units. The axis bounds are
  deliberately fixed and not chosen per round: picking between even three
  ranges would disclose about 1.6 bits about the asker, against an answer
  worth 1.73.

## Developing

You need `uv`, `wasm-pack`, a recent `node` and `python3`. The Rust toolchain
is pinned in `rust-toolchain.toml`, which rustup installs on first use.

```sh
npm ci      # once: the pinned wasm optimiser and minifier
```

Serving and testing work without that, on an unoptimised module. `deploy`
refuses without it, because that is the step whose output people download.

```sh
uv run build.py serve        # build if stale, then http://127.0.0.1:8787/
uv run build.py              # build, then every check
uv run build.py build        # the browser module only
uv run build.py check        # every check, no rebuild
uv run build.py check --fast # skip the slow ones: cargo test, wasm bindings
uv run build.py mutate       # the sabotage suites, about a minute
uv run build.py fmt          # format and lint, fixing what it can
uv run build.py deploy       # build, check, then list what to upload
```

It has to be served over HTTP rather than opened as a file: ES modules and the
streaming WebAssembly compile both need a real origin.

The protocol is documented where it is implemented: `crates/core/src` has a
module per layer, `budget.rs` derives every payload size from the crypto
rather than quoting it, and `crates/core/tests/properties.rs` states the
properties the design rests on.

The axis is 254 bands from 30,000 to 2,000,000, a step of about 1.67%, with a
range capped at 17 bands. Both numbers are bounded from outside: the band
count by what a link can carry, since each endpoint costs `log2(BANDS)`
encrypted bits, and the cap by what makes an answer mean anything.

**Changing the wire format.** `the_wire_layout_is_pinned_to_its_version` in
`proof/` proves the three claims the design rests on, for every integer
interval rather than for the axis the Rust enumerates, and says plainly what it
does not cover: everything that makes the numbers secret. `proof/README.md` has
the correspondence and the limits.

`crates/core/tests/fragment.rs` fails if any length changes, and its note says
what to do. The rule it enforces came from getting it wrong: a field was
dropped from the reply and the version stayed put, so payloads from the
previous build were read under the new layout and failed somewhere unrelated
instead of being refused as a different version.

### Checks

`uv run build.py check` runs all of these. Individually:

```sh
cargo test                            # 66 tests
cargo test -- --ignored               # the two proofs by exhaustion, about two minutes
cargo clippy --all-targets -- -D warnings
bash scripts/mutation-test.sh         # breaks the relation, expects the tests to notice
bash scripts/mutation-test-crypto.sh  # breaks the bit proof, same
bash scripts/check-wasm.sh            # both legs through the real bindings
bash scripts/check-http.sh            # MIME types, CSP, cache headers, no third-party references
bash scripts/check-proof.sh           # the Lean proofs, and what they rest on
node scripts/check-vault.mjs          # storage encryption: sealing, tampering, wrong passphrase
node scripts/check-diagrams.mjs       # each diagram depicts the relation it claims
node scripts/check-filing.mjs         # a reply lands on the friend it came from, once
node scripts/check-interval.mjs       # the picker's two handles, exhausted
python3 scripts/make-icon.py --show   # the hand-drawn 16-pixel favicon frame
python3 scripts/check-markup.py       # html, script and stylesheet agree
```

A passing suite is not evidence that the tests would catch a break, so the two
mutation scripts sabotage the implementation and report whether the suite
notices. A sabotage that no longer matches the code fails the run: it tested
nothing, and saying so quietly is how a suite rots. A sabotage that survives
does not fail the run, because a mutation can be equivalent to the code it
replaces; read the output and decide which it is.

### Publishing

`.github/workflows/ci.yml` checks every branch and publishes the page to
GitHub Pages from `main`. Pages cannot set response headers, so the page
carries its own Content-Security-Policy and referrer policy in `meta` tags.

Pages serves every file with `max-age=600`, so for ten minutes a browser
treats its copy as fresh and sends no request at all. A deployment therefore
does not reach a returning visitor inside that window, with or without an
ETag, and the entry page is the one file whose URL cannot carry a build tag.
So a visitor can be served the previous version entire, and the way out is a
hard refresh or waiting.

`deploy --stage` tags every subresource URL with one hash of the build, which
stops a fresh page loading a stale module: the tagged URL is one the browser
has never seen, so it has to be fetched. It does not do the converse. The
query is ignored by the server, so a cached page revalidating its own assets
is served whatever is current, and old markup can meet a new script. Each file
expiring on its own timer is what makes that pairing reachable rather than
theoretical. Anything the script binds to therefore has to be optional, which
`on` in `web/app.js` is for, and which `check-markup.py` enforces.

So the entry page is the expensive file to change and the assets are the cheap
ones, and volatility belongs in the assets. What the page does carry is a
contract: a browser keeps the copy it was served, and a script can only find
an element that copy already had. Adding an id costs nothing, because the
script treats anything newer as optional. Removing or renaming one is a
decision about everyone holding an older page, and a rename reads as a removal
to every one of them while passing every check that looks at the two files
together. `check-markup.py` pins the published set so that shrinking it has to
be deliberate.

Markup stays in the page rather than being built by the script, which is why
there is a contract to pin at all. It is what lets the lock form paint without
waiting for the WebAssembly module, which needs only the DOM and local
storage.

If a link from a newer version arrives at a stale page, the page refetches
itself past the cache rather than reporting that the link is bad, which it is
not. It does that once, and a marker in the address stops it repeating. That
covers a link arriving; it does not cover an ordinary visit.

## Licence

Copyright 2026 Gareth Lloyd. GNU General Public License v3.0; see `LICENSE`.
The published page serves a compiled WebAssembly module, and its source is
this repository.
