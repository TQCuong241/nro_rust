# Fusion timer against executed full-original Java

`fusion_timer_java.tsv` records 576 real `Fusion.update()` calls across twelve
disciple types, three genders, initial modes 0/4/6/8, living/dead disciples and
elapsed times 599500/600500 milliseconds. Independent original rounds 1/2
produce SHA-256
`8EB6313BF50F326AD0B5450422481C5D9545DF1B6575AA3FD7C55A757C19EEDD`.
The 500ms margin does not itself establish the exact deadline.

`fusion_timer_boundary_java.tsv` records 144 calls in mode4 at exactly
600000/600001ms. Independent accepted original rounds 2/3 produce SHA-256
`7390EEFA59B94F768117C7219A3613FA86E9CE3F7759C6F00D4C3FDD0BAAC7D5`.
The actual clock is not stubbed. Each equality call is accepted only when the
before/after millisecond readings are equal; otherwise a fresh owner, peer and
map are constructed and the attempt is discarded. Each accepted execution
witnesses 72 zero-width equality windows and 72 after-boundary windows. The
first boundary setup round fails compilation before measurement and is retained.

## Executed paths and comparisons

Every original round freshly compiles all559 original sources and the unchanged
library JAR. Real Pet, NPoint, Service and Map/Zone/join paths run. Thirteen body
slots and eight bag slots are empty; map0/caption metadata and client231 are
used. Only the transport is recorded, through an allocated session whose socket
constructor never executes. Original Java, catalogs, JAR and SQL remain intact.
No stats, due predicates or packet sequences are copied into a substitute Java
implementation.

The native tests invoke production `dispatch_due_runtime_actions`, including
due selection, generation validation, world-worker restoration and registered
scheduled senders. They do not call a fabricated timer output or send scheduled
messages twice. Actual encrypted TCP/handshake/frame decoding observes every
owner/peer command, count, payload and order. All point/vital values, fusion,
status, presence, bag, unfusion timestamp-change and timed-mode presence are
compared. Native dispatched-expiration counts are checked against source changes.
Java timed-mode presence is a semantic comparison, not a claim that Java has the
same materialized scheduler structure.

Each fixture has 864 owner/peer packets and 72 stochastic join-X fields. Only
those X fields are normalized; both source and native positions must remain
within masterX +/-10. RNG sequence equality is not claimed. Complete immutable
native reds measure 144 coarse and 756 boundary field mismatches. Both bounded
greens measure zero; the combined coverage is 720 cases and 1728 packets.

## Corrections and protections

Java's strict integer-millisecond `elapsed > 600000` leaves equality active.
Rust no longer expires at equality or within the first fractional millisecond
after its deadline; the focused regression checks equality, +999us and +1ms.
Only the pet-fusion due predicate changes, not hatch, item or chat deadlines.

Timed restoration now preserves the first point/peer-HP snapshot, resolves join
position relative to the live master with transport0, then sends effect, aura,
appearance and the second point/peer-HP snapshot. The invented zero-time packet
is removed. Owner point-before-join uses existing publication authorization.
Generation/retry, retained live HP/MP, hidden death without join/refill and
transactional world-attach checks remain. All14 focused fusion regressions pass.

The first whole-tree timer round retains all949 inputs unchanged and all77
gates finish, but it is rejected: one older pet-information unit still expects
expiration at equality. Cargo stops after that failed crate (732 passed, one
failed, thirteen suites), so its zero observed ignores is not a change to the
twelve-test ignored inventory. The old equality expectation now checks no
expiration there and expiration at +1ms; the state/presence assertions remain.
A later complete immutable whole-tree round is required for acceptance.

Audit totals are recomputed from executed native logs: 288 ordinary, 576 main
Porata, 144 guard and 384 sparse cases sum to 1392 cases and 10536 packets.
The immutable historical parent proof reports 1440 cases, an overcount of48;
it remains preserved and is not rewritten. New proof totals use the measured
1392, keep the sixteen bag-sort cases separate and add the720 timer cases only
when explicitly reporting controller-plus-timer coverage.

## Remaining limits

These source calls do not cover cooldown/going-home/missing-disciple branches,
factory/JDBC startup, full map geometry/physics, bomb preparation, equipment/
food/charm/card/monkey combinations, combat/healing or delayed publication races.
Native safety regressions do not substitute for a Java movement-sequence oracle.
Twelve existing ignored integration tests remain unexecuted. This is bounded
timer evidence, not whole-server parity or completion of the fix-all goal.
