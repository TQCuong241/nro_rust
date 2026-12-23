# Session-owned World departure and recorded index keys

This follow-up fixes source ownership at the departure command boundary
and cleanup of mutable Runtime session indexes. It does not establish
complete login/logout, persistence or common known-entity parity.

## Reproduced failures and root causes

The accepted pet-departure baseline has 1224 passing workspace tests.
New registry tests reproduce an older session deleting the newer owner's
by-player entry, or reclaiming it when reindexed. Replacing that old
session with NeedsCharacter has the same index-deletion failure.
Changing active account/area fields before removal or reindexing also
leaves stale entries under the previously indexed keys.

The actual Runtime interleaving starts with an active owner and disciple,
performs an explicit successful World retirement while the old Runtime
session remains, then activates a new session for the same player ID.
Only then is old-session cleanup invoked (disconnect, login rollback or
account eviction). Both ordinary map0
and offline map21 are covered. Before the fix, the old ID-only Leave
deletes the new World owner and disciple. Fixing only the compact
registry still leaves this World failure, preserved by a second red run.

This is a reproducible stale-callback boundary, not proof that two ordinary
concurrent logins alone produce the interleaving: World already rejects
duplicate owner admission with AlreadyInWorld. The retirement between
the two admissions is deliberate and must remain visible in the evidence.

## Source and index ownership changes

All three Runtime session-retirement paths send LeaveSession with the
exact source session ID. World checks the current owner's session before
any location removal,
hold release, remote/detached disciple or companion cleanup, source stamp
or packet construction. A missing owner or mismatched session is a true
empty, idempotent reply. A matching session uses the existing departure
path and its Java owner-before-disciple ordering. The legacy ID-only Leave
remains an explicit internal/administrative operation, not logout input.

Runtime retains the actual indexed account and player/zone keys separately
from mutable ActivePlayerSession fields. Unindexing removes only those
recorded keys, and by-player ownership only if it still names that session.
Explicit insertion may claim the current owner; ordinary reindexing cannot
steal a newer owner's existing claim. Location changes advance the recorded
zone key. Records and empty buckets are removed on cleanup; lookups remain
bounded hash-index operations, not a scan of all online players/accounts.

The three live Runtime route tests verify actual World targeting and a new genuine
SyncPet source context after the late callback, preserves the complete
new Active snapshot/index, and checks no departure bytes reach either the
new owner or an observer. Repeated old cleanup also emits nothing.

## Executed Java reference and explicit boundaries

The reference extracts the original Zone.removePlayer(Player) body without
rewriting it. Full-file and LF-normalized member SHA256 fingerprints are
checked before/after every fresh compilation and execution. One method in
one original source file executes. Player objects, pair construction and
the six collection fixtures are adapters; Player constructors, Zone
constructors, Client maps/remove callbacks, thread timing, wire transport
and DAO/database code are not executed by this new oracle.

Twelve frozen observations cover three master IDs (1, 42, 2147483649),
old/new reference presence, removal of the old owner and disciple references,
and repeated removal. The original collection operations retain distinct
new references even when the IDs are equal. The adapter keeps Object
reference identity; inspection finds Player implements Runnable and has
no equals override, but that class inspection is not execution proof.

Rust compares all nine representable lifecycle rows, including a missing
owner, ordinary departure and a newer same-ID owner/child surviving stale
departure. The three Java rows with both old/new references in one zone
cannot be represented by Rust's unique-owner World model: the test checks
AlreadyInWorld and unchanged checkpoint instead, and does not claim a
12-row Rust equivalence. Collection fixtures are single-threaded; no Java
multi-threaded race or complete Client global-map behavior is claimed.

Independent World tests exercise visible, GoHome/remote and fused/detached
disciples with an actual registered companion. Five stale session IDs per
state return empty and preserve the complete deterministic World debug
checkpoint, source-presence identity/session/sequence and actor membership.
The extra ID shares the current session's low 32 bits but is a different
uint64 session, preventing an accidental wire-width ownership comparison.
The genuine current session subsequently retires all owned actors. These
are World lifecycle tests, not live database or performance benchmarks.

## Validation evidence

Evidence lives under `target/java-parity/session-retirement-validation`.
The first registry/disconnect attempts fail to compile because the new
Memory repository fixture needed boxing; these are not behavioral red proof.
`registry-second-red.log` captures both owner-index failures.
`mutable-index-red.log` captures character-transition and old-key leaks.
`registry-green.log` and `mutable-index-green.log` pass after the index fix;
`late-disconnect-third-red.log` still shows World deletion at that stage.
`world-session-first-check.log` and `late-disconnect-first-green.log`
pass after the session-owned World command. The subsequent source audit
finds the same ID-only Leave in login rollback and account eviction:
`rollback-eviction-red.log` has one passing disconnect route and two
failing auth routes on the same fixture. Both auth routes now use the
captured old session ID. `all-retirement-routes-focused-green.log` passes
all 30 publication tests, including all three routes on both map types.
Independent complete gate
rounds are accepted only when every recorded exit code is zero.

The first two full rounds are accepted for the intermediate disconnect/
index fix: each has 1231 passed, zero failed and 12 ignored
across 35 suites. Runtime has 329 library tests and World has 299 unit
plus one integration test. All 19 gate exits are zero, with 21 baseline/
current Clippy diagnostics and none added. The new 12-row Java fixture
and all previous departure48, retirement48, presence54, fusion16, alias28
and boss4063 references match freshly compiled execution; all original
fingerprints and Rust source snapshots remain unchanged. Those rounds
precede the two additional auth-route fixes and are not final evidence
for them. New complete rounds use the final source set, including auth.rs,
and are accepted only after every gate passes again.

Final rounds3 and4 are independently accepted after all three route
changes and the uint64 alias regression: each has 1233 passed, zero
failed and 12 ignored across 35 suites.
Runtime has 331 library tests and World has 299 unit plus one integration
test. Every one of the 19 exits is zero, with 21 baseline/current Clippy
diagnostics and no new warnings. All fresh Java references and source
fingerprints match. Both final rounds and this checkpoint use the same
Rust sources and fixtures; only validation documentation changes after
the accepted runs.

## Remaining scope

Per-player/global logout sidecars, stale persistence writes, account-offline
metadata and other session/request ownership boundaries still need their
own evidence. Direct map-arrival, presence broadcasts and raw returned
initializers do not yet share a complete known-entity ledger. Early damage,
same-area clear replay, full initializer freshness and legacy effect/
progression/movement streams remain open. Full HTVV admission/timing,
fusion stats/calPoint/revival, map113 geometry, costumes, DAO/DB and wider
multi-client gameplay remain unproven. F01/F05/F07/F11 and the overall
user goal are not declared complete.

Source inspection additionally finds PlayerLeft carries player ID/zone
but no source-session or opaque receipt, and non-pet updates bypass the
pet publication stamp. A previously generated old PlayerLeft reaching
publication after a new initializer needs its own TCP reproduction and
fix. This is an inspection candidate, not executed parity evidence or a
claim covered by the source-command guard.
