# Full-original NPoint arithmetic reference

This family executes the unchanged original `player.NPoint`, `player.Player`,
`player.Pet`, `player.SetClothes`, `services.ItemService`, and their real dependencies.
All 559 original Java source files are compiled with the bundled `LIB_SALE.jar`.
The reference loads the two actual item and item-option JSON exports, seeds only
the intrinsic-zero catalog entry, and never initializes the original server manager.
A security guard denies socket access, subprocesses, runtime escape, and writes
outside each fresh output directory. All forbidden-action counters must stay zero.

## Frozen fixture

- `npoint_arithmetic_java.tsv`: 32,180 executed rows.
- SHA-256: `A85549ED8CBD8CC57CA95A9AEC9ED1F3FBBA49E9DD0A51341AA17B9DA008B724`.
- Two independently compiled initial references produce identical bytes.
- Both owner and real disciple objects: 16,090 rows each.
- The master calls real `calPoint`, including its recursive disciple calculation.
- Real `SetClothes.setup` precedes calculation; no precomputed point adapter is used.
- Ten base profiles include rounding, zero bases, integer boundaries, double
  conversion boundaries, long-addition overflow, defense, and critical overflow.
- Twenty option IDs: 0, 2, 6, 7, 14, 22, 23, 47, 48, 49, 50, 77, 103, 147,
  156, 117, 176, 16, 114, and 148.
- Single options, two/three-piece accumulation, ordered mixed options, reversed
  snapshot storage order, and 655/656/1310/1311 short-reduction increments.

## Parity and deliberate safety boundaries

15,798 rows produce HP/MP maxima of at least one and nonnegative damage, defense,
and critical. These rows compare directly to the original Java values. Disciple
current HP/MP also compare directly in this cohort. Owner speed compares to the
original signed-byte calculation represented as its unsigned wire byte.

The other 16,382 rows expose zero or negative original maxima/combat values under
stress input or overflow. They are **not raw Java parity claims**. Rust retains
its established valid-snapshot invariants: final HP/MP maxima are at least one,
and final damage/defense/critical are nonnegative. The test compares the exact
Java arithmetic followed by these explicit final bounds. Disciple refresh must
remain panic-free and pass snapshot validation. Its current vitals use the bounded
maxima rather than importing negative Java current vitals.

The first complete native run checks every row and finds 21,952 discrepancies.
After the arithmetic repair it checks the same frozen rows with zero discrepancies,
where discrepancies are evaluated using the cohort rules above. Compilation or
setup failures cannot count as behavioral red or accepted evidence.

## Repair scope

Equipment additions/multiplication use Java `int` wrapping; base long additions
wrap before the original double-to-int conversion and `cn.readInt=true` cap.
Ordered percentage operations use Java `long` wrapping and truncating division.
Defense multiplication and critical addition also use Java `int` operations.
Option 117 uses its maximum nonnegative contribution before reduction; option 156
uses its original `short` accumulator. Option 176 applies only to real players,
not disciples. Body-index order controls percentage application even when a native
snapshot stores equipment in a different vector order.

## Limits and next work

The frozen legacy follow caller family used precomputed point values. Full-workspace
regression exposes 720 first-attempt state mismatches after the verified integer
cap repair, although its capped wire packets still agree. Its old TSV stays unchanged.
A separate full-original supplement executes 2,880 real point evaluations and
1,440 no-dispatch controls across all 4,320 dependent follow rows. The native caller
test now uses that supplement for before/after point state and still checks every
old inventory, body, clock, owner-packet, and peer-packet expectation.

The supplement is `crates/nro-server/testdata/follow_npoint_java.tsv`, SHA-256
`CB867F307ED74F3CB2749F60515CA052D5B12990319E15C940714642032357C9`.
It inherits the two synthetic follow types and the previously executed caller's
dispatch counts; it does not claim that the full original controller was executed.
It uses real original item classes and actual bag templates, and rejects any
training-armor bag or nonempty-body case outside the inherited family scope.

These are calculation probes, not admission tests: neutral actual item template 0
may be installed into multiple slots to isolate option arithmetic. Existing owner
equipment and equipment-admission families remain separate. This family does not
prove the complete NPoint implementation, clothing/set/costume/train-armor caches,
dependent parent/public point phases, fusion, cards, intrinsically timed effects,
world/DAO behavior, negative transfer indices, or final publication races. Source
set bonuses and their counting aliases still require full-original execution.
The overall fix-all goal remains active.
