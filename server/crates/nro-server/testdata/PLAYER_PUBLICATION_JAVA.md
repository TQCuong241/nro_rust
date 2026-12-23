# Source-owned player departure publication

This follows the accepted 1233-test session-retirement baseline. The command
fence does not authenticate a reply that World already generated before a
successor joined. This document covers that separate publication boundary,
not complete login/logout, common known-entity or gameplay parity.

## Reproduced failures

`queued-owner-red.log` performs a genuine LeaveSession, holds its response,
removes the old Runtime session, admits the successor with the same player ID,
and sends the actual owner/disciple initializer to an observer over encrypted
localhost TCP. Dispatching the held reply then queues an unwanted departure.
The initializer is checked byte-for-byte using the real encoders. This is an
explicit retirement/rejoin fixture, not two duplicate simultaneous admissions.
`queued-owner-first-red.log` is only a fixture compilation error, not behavioral
evidence. The follow-up TCP tests also cover a reused source SID and no disciple.

`offline-owner-red.log` independently reproduces an owner departure sent to an
offline-map observer with no disciple. Java exitMap explicitly suppresses this
packet. The existing pet-only offline guard was insufficient.

## Source proof through enqueue

World PlayerJoined/PlayerLeft carry allocation identity, source SID, source
area, a monotonic membership sequence and a sealed publication authorization.
The seal freezes event fields, the final presence of that response's source
cohort, and the actual recipient allocation/session/membership. Encoding-only
contexts have no seal and cannot authorize Runtime publication. PlayerJoined
remains a control event; the existing wire encoder still produces the Java
owner -6 before disciple -6 with the original Java signed-int payload cast.

Relocation's left/joined pair shares one final-presence lease. It remains
publishable during that membership; a later departure or round trip invalidates
both proofs, even for the same actor/session/area. Same-area no-op commands do
not invent a new membership. Terminal replies remain usable after Runtime
removes the source session, but cannot act on a newly bound owner allocation.

Runtime checks the source before departure side-effect processing, updates only
the matching active actor context, and checks source and recipient again while
holding the registry/outbound locks. Final nonblocking enqueue also holds the
source and recipient membership leases in stable lock order. World issuance
uses those same leases. The concurrency test proves issuance cannot advance
during that final enqueue callback and an expired callback never runs.

The direct broadcast_player_presence path uses the same leases and records an
observer watermark only after its complete reliable initializer batch is
accepted. Per-recipient departure receipts are shared by reply clones; partial
delivery, replay and quota rejection are tested separately. A rejected enqueue
does not consume a receipt or change the recipient state. Retry tests explicitly
replace the fixture's localhost transport with a working one; they do not claim
that production reconnection reuses a SID.

Watermark witnesses are weak references to issuance leases, not a global
retired-player tombstone set. Live prior witnesses survive a newer initializer;
dead witnesses/entries are pruned on subsequent delivery commits. Seals and
their frozen recipient evidence live with active contexts/in-flight replies.
Owner and disciple delivery ledgers share one boxed publication state, keeping
the compact session enum below the existing size-warning threshold without
suppressing a lint or adding separate boxes for the two maps.

## Executed Java and wire evidence

No Java source is edited and no new Java method is claimed. Fresh execution
uses the existing departure and session-removal reference generators, original
unmodified extracted bodies, and checked LF-normalized full-file/member hashes.
The new TCP fixture consumes six executed disconnect rows: master IDs 1, 42,
2147483649, normal map5/offline map21, power0. It checks observer bytes and source
ordering exactly, then verifies replay is quiet. Other power rows remain covered
by the existing service fixtures and fresh Java comparator.

The reference's session/transport/DAO adapters are still adapters, not execution
of the complete Java server, database or concurrent logout scheduling. Rust
membership seals and the late-callback tests are correctness invariants around
that boundary, not an assertion that Java executes asynchronous sealed replies.

## Validation and open scope

Evidence is under target/java-parity/player-publication-validation. Focused
checks cover 38 TCP publication tests and 3 World/source-lease tests. The final
VERIFY_RUST.ps1 snapshots both new modules and all affected lifecycle files,
runs workspace/docs, existing Clippy baseline comparison, offline bootstrap,
168-case skill probe, parser/manifest checks, scoped whitespace, inspection and
all seven fresh Java reference families without overwriting earlier rounds.

Final independent round-2 and round-3 are both accepted: 1244 passed, 0 failed,
12 ignored, 35 suites, all 19 gate exits zero. Runtime has 339 library tests;
World has 302 unit tests plus one integration test. This adds 8 Runtime and
3 World/source-lease tests to the 1233-test baseline. Clippy retains the 21
baseline diagnostics with zero new signatures. The skill probe accepts all
168 cases; all 11 generator tests pass. Each round freshly verifies 12 session,
48 departure, 48 retirement, 54 presence, 16 fusion, 28 alias and 4063 boss rows.
All fixture comparisons and original Java fingerprints match. Source snapshots
match before/after each round, between both rounds and the final source tree.
Ignored tests are still unexecuted; these results do not imply database coverage.

Preliminary round-1 also has 1244 passing tests but is not an accepted gate:
it adds a session-enum size warning and attempts to copy a nonexistent alias
summary file. The alias verifier returns its accepted JSON on stdout instead.
The new verifier now preserves that JSON and treats artifact-save failures as
gate failures; historical rounds are not rewritten. Compact combined ledger
storage resolves the warning without lint suppression. Both final rounds run
after those corrections.

Full map-arrival/raw initializer streams, pet/direct-arrival known-entity
watermarks, damage-before-init, companion/egg/hold departure events and stale
gameplay/appearance/effect streams,
concurrent departure side-effects after prefilter, trade/Mabu/logout sidecars,
pending persistence/account-offline ownership, other request/command session
fences, full HTVV/fusion/stat/revival/map113/costume behavior, actual DAO/DB,
wider gameplay and stress/performance remain open. F01/F05/F07/F11 and the
overall goal are not closed by this slice.
