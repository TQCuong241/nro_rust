# Session-owned trade and Mabu cleanup

This stage follows the independently accepted 1244-test player-publication
baseline. That older result does not validate the new code. The global goal
remains active; this is a bounded cleanup, request and trade-publication slice.

## Reproduced failures

`target/java-parity/session-sidecar-validation/sidecars-red.log` contains nine
behavioral failures: delayed disconnect, login rollback and duplicate-account
eviction each removed a successor's active trade, pending invite or Mabu cache.
Each fixture genuinely retires the older World session, keeps its Runtime
record, activates a new allocation with the same player ID and a new SID, then
invokes the older cleanup. Trade/invite creation uses the actual Runtime APIs;
the Mabu record is an explicit seeded adapter, not full event admission.

`trade-wire-behavior-red2.log` independently records a real byte mismatch:
Rust sent trade-close before an offline notice; original Java sent cancellation
notice before trade-close. `trade-wire-red.log` and
`trade-wire-behavior-red.log` are fixture import/column errors, not evidence of
production defects. `trade-world-retirement-red.log` reproduces an accepted
gold offer from an actor already retired in World but still present in the
Runtime PID index. Its other test failed during fixture handshake and is not
counted as a separate behavioral reproduction.

`trade-persistence-red.log` uses the real in-memory repository and an explicit
persistence-lock barrier. While final acceptance waits, one participant is
genuinely retired and a successor admitted. The old staged trade nevertheless
changed stored gold/version. The regression checks both replaced participants
and new/reused SID allocations, exact repository snapshots, Runtime snapshots,
trade removal and absence of packets on the successor's encrypted TCP client.
This is not a live database or DAO test.

## Executed Java reference

`trade_session_java.tsv` has 48 frozen rows: master IDs 1, 42 and 2147483649;
independent old/new trade presence; old/current source; cancellation/timeout.
Distinct owner references and distinct peer references deliberately have equal
numeric IDs. The selected source's transport is disconnected. Java's original
reference-keyed PLAYER_TRADE map removes only the selected trade; the other
pair survives and repeated cancellation/expiry is silent.

The generator extracts unchanged bodies of eight methods and two fields from
five original files: TransactionService.cancelTrade and PLAYER_TRADE;
Trade.cancelTrade, closeTab, dispose, update and TIME_TRADE;
Service.sendThongBao; Player.sendMessage; Util.canDoWithTime. Fresh javac/java
execution checks pair removal, disposed fields and IDMark reset, ordered
command/payload bytes, quiet source transports and replay. Constructors,
Session, Message and IDMark setters are adapters. Timeout seeds lastTimeStart;
the original time predicate and update method execute. No original admission,
successful commit, persistence, scheduler thread, full server or DAO executes.

The frozen TSV SHA-256 is
`B01BFE2CA9B7A51F25DE7EC2071A1CADD57B12D590F2496FFCC3C33787A4E89A`.
Fresh verification records source/member LF hashes before and after and fails
on changed rows or source fingerprints. It never edits original Java.

## Ownership boundary

SessionPlayerOwner captures player ID, source SID and allocation identity from
the actual sealed World admission. Cleanup may use this frozen object after
World retirement; it must not substitute a successor found by player ID.
Trade participants, pending invites and Mabu cache entries retain that owner.
Active trades have an owning SID index plus a latest-player index; removing an
older trade clears either index only if it still claims that trade. Cooldown
records also match the owning allocation instead of inheriting a PID timer.

Request admission additionally checks the canonical Runtime owner and current
World membership. Invite acceptance authenticates the original inviter; the
recipient's numeric ID semantics are retained rather than claiming an
unexecuted Java recipient-reference rule. Lock/accept resolve the captured
counterpart, never the latest same-PID actor. After waiting for persistence,
both participants must still be current before refreshing vital/version data
and invoking atomic storage. PID-only pending-save fallback is not used there.
Final live-state application checks allocation ownership as well.

Cancellation/expiry sends the executed Java notice `Giao dịch bị hủy bỏ` before
command -86/payload 07. Exact-owner cleanup delivery holds the session registry
through enqueue, including still-connected old objects. Open/lock/post-I/O
notifications additionally require current membership and hold its ordered
publication lease through final enqueue. Returned source replies are checked
against the captured owner, but this is not a new reply envelope carried all
the way through the generic network dispatcher.

The Rust 48-row regression creates trades through actual APIs, retires/rejoins
both owner and peer, uses four encrypted localhost TCP clients, disconnects the
selected source sender, and checks bytes, exact ownership, pair survival,
latest indexes and quiet replay. Other regressions cover delayed cleanup,
retired requests, counterpart rejoin, same-SID sender rebinding and the
post-wait persistence barrier. Reused SID cases are explicit allocation-seam
fixtures, not a claim that production SID reuse normally occurs.

## Validation

Final full-workspace rounds and their source snapshots are recorded in
`target/java-parity/session-sidecar-validation/`. Do not substitute the older
1244-test baseline or intermediate focused runs for a final accepted round.

Default-parallel round 2 accepted 1259 passed, 0 failed, 12 ignored and 35
suites, with all 20 gates zero and Clippy 21 baseline/21 current/0 new. However,
rounds 1 and 3 failed the existing E2E autosave maximum-tick assertion at
52.1279 ms and 53.6191 ms versus its unchanged 50 ms threshold. The isolated
E2E rerun passed. The cause is not established; contention on this four-logical
processor host is a hypothesis, not a verified production fix.

Final verification explicitly uses one outer test worker to isolate unrelated
test harnesses. All tests, their original thresholds and internally concurrent
stress scenarios remain enabled; none are retried inside an accepted round.
The worker count and verifier itself are included in recorded evidence.
This does not certify stability/performance of the default-parallel suite.
TSV trailing separators are meaningful empty columns and remain frozen;
whitespace checks do not strip them. Java fresh verification checks full bytes.

Final independent rounds 4 and 5 both accepted: 1259 passed, 0 failed, 12
ignored, 35 suites and 20 zero gate exits per round, using one outer worker.
Runtime has 354 library tests, World 302 unit plus one integration test, and
Services 274 passed plus four ignored. Clippy is 21 baseline/21 current/0 new;
the skill level sweep accepts 168 and rejects zero (skill 8 is Runtime-only),
and the manifest parser has 11 passing tests. Offline bootstrap, docs,
manifest/source inspection and scoped whitespace pass.

Each round independently rebuilds all eight Java families: 48 trade, 12
session, 48 departure, 48 retirement, 54 presence, 16 fusion, 28 alias and
4063 boss rows. All frozen fixtures and source fingerprints match; fresh
execution directories differ for each family between rounds, and all five
boss modes match. The four before/after source snapshots and current hashes
of 25 scoped source/fixture/verifier files are identical. `final-proof.json`
records the aggregate acceptance. No Rust source changes follow these rounds;
only this validation document and journal receive final results.

## Still open

Mabu UI/progression/timer reads and return-home actions still need their own
through-action ownership work and original Java oracle; this stage verifies
only exact-owner cleanup. A participant can still retire during actual slow
repository I/O after the new post-wait check; admission/pending-save/account
metadata fencing needs a broader persistence transaction boundary. Generic
returned request replies and cooldown collisions under artificial SID reuse
also require wider lifecycle review. No full successful-trade/admission Java
parity is claimed. Raw map-arrival initializers, common known-entity ordering,
companion/egg/hold provenance, remaining HTVV/fusion/gameplay and live DB/perf
validation are separate open work; F01/F05/F07/F11 remain open.
