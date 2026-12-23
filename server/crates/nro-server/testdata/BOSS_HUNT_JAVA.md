# Separate boss-hunt counter and Java persistence evidence

The full repair goal remains active. The actor-owned combat reward proof in
`target/java-parity/combat-reward-validation/final-proof.json` describes an
older tree. It does not certify the counter and persistence changes here.
This stage's authoritative acceptance artifact is
`target/java-parity/boss-hunt-validation/final-proof.json`; it is created only
after two distinct unchanged-tree rounds meet every gate.

## Reproduced failures and correction

Original Java stores `PlayerEvent.eventPointBHM` independently from the inventory
wallet. Its add/subtract methods use signed Java int arithmetic. Boss.reward
increments that counter by one, while NDVSqlFetcher and PlayerDAO use the named
`event_point_boss` column. Rust previously added the reward to `event_currency`,
capping it at i32::MAX, and omitted the separate counter from its codecs.

`runtime-boss-hunt-real-red.log` records genuine actual-World mismatches for all
27 base-reward profiles. Wallet 0 becomes 1, wallet 40 becomes 41, and an i64::MAX
wallet is cut to i32::MAX; the BHM counter stays unchanged. A separate journal
test initially fails before reaching persistence because its fixture omits the
required players.json. That setup failure is corrected by seeding both account
and player files; it is not counted as evidence of journal data loss.

`boss-hunt-real-path-red.log` records four codec/query/save failures. The later
`full-java-dump-counter-red.log` independently reproduces a 67-column original
SQL dump losing BHM, fireworks and lucky-money counters. The same test passes
after decoding their actual original columns, not inventory balances.

`EventPointState.boss_hunt` now uses wrapping add/subtract. The authentic,
actor-owned, once-only BossReward callback updates this field without changing
the wallet or adding a currency packet. Canonical 12H Mabu still skips the base
hunt reward. Existing replacement, clone replay, tampered-body, map/scope,
encrypted-notice, real egg-kill and actual boss controls check the new counter
and retain wallet-preservation checks.

The native writer includes event_points.boss_hunt. The active mongodb_repo
decoder recognizes a top-level event_point_boss alias, defaults absent historical
values to zero, and lets the native nested field take precedence. Numeric types,
signed bounds, duplicate known keys and nested fake keys are tested. It does not
read opaque metadata as a counter. The unreferenced codec mirror is not used as
the production fix.

MariaDB's projection appends event_point_boss at index 29, preserving all existing
indices; old 29-field projections default BHM to zero. Update and create SQL use
the named separate column. The original nrokrai.sql player schema is checked
from source: 67 columns, BHM index 56, fireworks 65 and lucky money 66. Full dump
imports decode those signed counters, while shorter supported historical dumps
retain defaults for absent columns. No live database is opened.

A real World reward at BHM i32::MAX, wallet 40, fireworks 909 and lucky money 1010
passes through save_active_sessions and the actual change-journal repository.
A fresh repository cold reload returns BHM i32::MIN, the unchanged wallet and
unchanged neighboring counters. Native roundtrips also check all 27 Java base
profiles. Adjacent item-box tests preserve an independent BHM balance.

## Fresh original Java reference

The frozen `crates/nro-domain/testdata/boss_hunt_java.tsv` has 279 rows:
180 add/subtract cases, 27 unchanged base rewards and 72 uninterrupted sequence
steps. Its SHA256 is
`75CED3AF243D1F568E642497AC80668DA649916BF0F29502243D50118D20F99A`.
Inputs include signed minimum/maximum boundaries, negative/zero/positive values
and wallet 0, 40 and i64::MAX. Same-ID successor objects remain unchanged.

The complete unchanged PlayerEvent class is compiled using a packaged Player
adapter constructed with the actual PlayerEvent(this) constructor. The original
Boss.reward body executes unchanged. Seven unchanged JDBC assignment statements
run against a ResultSet adapter; ten actual DAO save getter expressions bind
against their original ten-column group. Five original files yield six records,
including the original SQL schema definition. Before/after/current source and
member records are checked. The reference uses authored player/wallet, callback,
notice, JDBC and fusion adapters, not the full original application server.

The original DAO has a neighboring event/fusion binding mismatch: its SQL tail
places fusion fields before fireworks/lucky money, while its argument tail puts
the latter before fusion getters. BHM's own position is correct. The reference
captures this actual order; it does not invent a contiguous seven-column save
oracle. Rust saves each supported counter by name instead of copying that
neighbor corruption. Complete DAO execution and real driver/SQL behavior are
not proven.

## Acceptance and remaining scope

VERIFY_RUST requires the complete workspace, doc tests, existing probes,
bootstrap validation, generator checks, whitespace checks, the unchanged Clippy
baseline and twelve freshly compiled Java reference families. VERIFY_FINAL
requires two accepted 1334-pass/0-fail/12-ignored/35-suite rounds, Domain 48,
Persistence 117, Runtime 401, World 325 plus one integration test, 24 zero gates,
16074 Java cases per round and 24 distinct compiled Java directories. All four
source snapshots must equal the current discovered Rust/Cargo/TSV/script
inventory. The 50ms E2E threshold and single outer worker remain unchanged.

Both final-round-1 and final-round-2 are executed and accepted. The aggregate
final-proof.json confirms all of these gates, 408 discovered source hashes
matching all four snapshots plus the current inventory, and unchanged original
source/member records across both rounds and the current source files.
The proof explicitly records goal_complete=false.

Fide's original map-5 menu and dedicated SHOP_DIEMSANBOSS purchase method read
and spend BHM. Rust deliberately keeps that shop in its unmigrated fail-closed
purchase guard. The separate balance does not justify redirecting every Event
currency shop or enabling the original purchase without its own capacity,
delivery, option-76 price and wire tests. Menu/purchase parity remains open.

No speculative migration converts existing event_currency balances into BHM:
the wallet also serves other economy/gift paths and historic reward provenance
is unavailable. Detached original-actor settlement, other reward/task/drop/pet
paths, full subclass dispatch, final reply enqueue, target/stat/scope revisions,
NPC/map flows, event RNG, slow-I/O/live-DB behavior and default-parallel
performance remain separate unresolved scope. This stage is not full parity.
