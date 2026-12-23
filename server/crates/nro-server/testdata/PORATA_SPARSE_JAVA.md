# Sparse Porata bags and live-master attachment

`porata_sparse_java.tsv` records 384 executions of actual public
`UseItem.doItem` against all 559 freshly compiled original Java sources and
the unchanged original library JAR. Two independent original runs produce
SHA-256 `933F7D98FFB57E909621080625076C8788999DA57A3A6318C5FD5BA55536361E`.
Original sources, source catalogs and SQL remain unchanged. The transport
alone is recorded; its socket-session constructor never executes.

## Sparse controller coverage

Eight logical-slot layouts cover contiguous and sparse eight-slot bags,
multiple 921 earrings with different point/speed options, 454 and source item
193, positive/negative speed options 16/114/148, and selection by either the
highest matching slot or template ID. Each layout runs three genders, both
earring templates and initial fusion modes 0/4/6/8. The disciple is living,
type 0, with thirteen empty body slots; all item quantities are one.

The oracle executes actual Pet/NPoint/Service controllers, InventoryService
sorting, Map/Zone construction and actor detach/join. It captures final
owner/pet stats, status/fusion, presence, timestamp-change truth, every owner
and peer command/payload/order, and complete initial/final logical bags.
The native test runs the actual handler/world worker and encrypted TCP codec;
alternate inputs reverse Vec storage without changing logical slot numbers.

Only the two-byte stochastic spawn X field is normalized. There are 384 such
fields across owner and peer packets, and both source/native positions must
remain within master X +/-10. All other bytes are exact. The complete native
red measures 36 mismatches: 18 owner speed states and their 18 point packets.
The bounded green measures zero mismatches over 4,128 packets and all 384 bags.

## Point-cache correction

Actual Java calculates NPoint speed before the later bag sort. Sorting can
move a different 921 earring into the lowest logical slot, but that alone
does not recalculate NPoint. Rust now keeps speed in the transient point
calculation state alongside calculated point values. A real subsequent
point calculation replaces it; an uninitialized state retains the existing
cold calculation fallback. This does not persist runtime cache fields.

The first sparse native round mistakenly expected 192 stochastic fields,
counting actor joins but not both recipients. It is preserved as a rejected
setup round, not acceptance. The fixture itself records 384 fields unchanged;
the next complete red uses that source-observed count. No expected payload,
point value or frozen original fixture is altered to obtain green.

## Attachment safety regression

The generic retained-pet attachment had started accepting a stale absolute
position, undoing its near-current-master preparation. A dedicated regression
first records position (0,0) instead of (850,321) after the master moves.
The generic path now retains its established near-master placement. Porata
uses an explicit X-offset command, resolving both coordinates from the live
world master when the command executes, while retaining transport 0.

Two native world regressions cover moved masters, actor identity, live
vitals, and six live/hidden-dead cases at offsets -10/0/10. A hidden dead
disciple stays absent and is not refilled. The first added dead-case setup
incorrectly tried to fuse a dead disciple; that rejected round is preserved.
The corrected setup fuses a living disciple and then records hidden death,
without weakening production preconditions or final assertions.

These movement regressions are native safety checks, not an executed Java
movement-sequence oracle. Ordinary presence still defaults to transport -1;
ordinary timer/guard interactions and RNG sequence identity are unproved.
Bounded ordinary-controller start coverage is documented in `ORDINARY_FUSION_JAVA.md`.

## Scope limits

The original TransactionService thread runs unchanged during measurements;
only the owned JVM is torn down after output, coverage and offline-safety
assertions finish. No live account, external network, process launch, JDBC,
factory execution or original-source mutation is allowed. Source map0 metadata
is loaded, but geometry is 1x1 without mobs, NPCs or waypoints.

This does not prove sparse bags at other capacities, arbitrary quantities or
absolute Java timestamps, cooldown boundary races, clothing/timer/card/food/
charm/monkey controller combinations, overflow/combat/healing interactions,
delayed publication, factory/JDBC execution or map physics. Historical full
round `porata-full-source-2` passes 1,426 tests before this newer source and
is not its acceptance evidence. New full-round manifests are authoritative;
neither bounded oracle equality nor a workspace pass completes whole-server
Java parity. The overall goal remains incomplete.
