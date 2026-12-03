# Surviving the first format change

A review of the version-durability paths found the wire format in good shape
and the stored state not. The envelope is versioned, pinned by a test, and
refuses an older payload before interpreting its body. The blob holding every
round's secret key is versioned nowhere, and the page hides the failure when it
cannot be read.

These four stages are what make the first upgrade survivable. They are not
needed today, with one format shipped and no users, which is the only time they
can be added without a migration of their own.

## Stage 1: Version the stored round state
**Goal**: A future change to the round state is distinguishable from damage.
**Success Criteria**: `to_state` writes a leading version byte. `from_state`
refuses an unknown version with an error that says so, separately from refusing
a malformed blob. New code can tell an old blob from a corrupt one.
**Tests**: a round-trip through the new layout; a blob with the version byte
changed reports an unsupported version rather than damage; a truncated blob
still reports damage; the state layout is pinned to its version, so changing
either without the other fails.
**Status**: Complete

## Stage 2: Stop the page hiding an unreadable round
**Goal**: A round that cannot be read is visible, not dropped.
**Success Criteria**: A round whose state fails to parse renders a card saying
so. The empty state is never shown while rounds exist.
**Tests**: the filing check covers a round with an unreadable state, asserting
the activity list length matches the stored round count.
**Status**: Complete

## Stage 3: Version errors tell the truth
**Goal**: The advice matches what went wrong.
**Success Criteria**: An older payload is told it cannot be read; a newer one is
told to reload. A single corrupted byte at the start reports damage rather than
a version mismatch, which is what the checksum is for.
**Tests**: the error for a version below the current one differs from the error
above it; corrupting the first byte of a valid envelope reports damage.
**Status**: Complete

## Stage 4: A way out of a vault the code cannot open
**Goal**: A refused vault is recoverable without developer tools.
**Success Criteria**: The lock panel offers copying and then erasing the
stored data when the record cannot be opened, and says what happened. The
refusal carries the version that wrote the record, which is what a reader for
that shape would key on, and what lets the message name both versions.

No registry of readers for older versions was added. An empty one helps
nothing: the version that needs a migration will arrive with the migration, and
the refusal is one line at that point. Carrying the stored version is the part
that has to exist beforehand.
**Tests**: the vault check covers the refusal carrying the stored version, and
that a reader for an older version can be registered and is used.
**Status**: Complete
