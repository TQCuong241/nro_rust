# Actor-owned combat results and original Mabu reward evidence

This continuation audits result consumption after an actual World attack. The
previous combat-intent proof is historical and does not certify the newly
modified tree. The full repair goal remains active.

## Actual ownership and replay failures

`target/java-parity/combat-reward-validation/result-owner-red.log` contains four
genuine Runtime failures. Actual World boss deaths credit replacement actors
with both new and reused session IDs, and actual mob damage credits a reused
allocation. The boss replacement's currency changes from 900 to 901; the mob
replacement's power changes from 2000 to 2039. Valid current-owner controls
first receive an award, then cloned results award them again. These tests do
not construct unauthenticated death events to manufacture the failure.

World now issues direct mob observations as well as the existing outgoing
combat observations. Separate typed BossReward and MobProgression receipts
share consumption across observation/response clones. The authentic original
event body, original allocation and actual publication source are required.
The only ignored body field is the rendered MobDamaged drops vector, because
the real drop attachment path adds those outputs before progression consumes
the original hit. Damage, HP, target IDs, zone and progression inputs remain
sealed. A rejected or unavailable callback does not consume the receipt.

Actor-global rewards deliberately survive movement and new combat scopes on
the same allocation. The original and current publication must share the
actual actor source, not merely equal numeric player/session IDs. Current
membership/publication leases remain held through profile mutation. Scoped
Mabu point/menu receipts retain their stricter original-run rules. Rejecting
a replacement does not settle or persist an earned reward for a detached
original actor; that separate lifecycle is not certified here.

Boss task/hunt consumption resolves the frozen allocation and canonical boss
ID. Base reward sends the original Vietnamese notice without the former extra
currency packet. Canonical 12H Mabu does not call the base hunt reward. This
special case is not certification of every Java subclass's virtual dispatch.
The old egg test is replaced by real skill learning, egg summoning and an
actual egg boss kill, with a valid first award and silent clone replay.

Seven World tests cover wrong consumer, missing/altered body, forged encoding
context with attached genuine publication, legitimate rendered drops, new and
reused allocations, map/zone/scope changes, retry, clone replay and a held
callback lease. Runtime checks cover replacement rejection, movement without
losing legitimate rewards, tampered/stripped receipts, actual Mabu/base reward
separation and exact notice bytes through encrypted loopback TCP. A source-less
encoding context never becomes a real actor by copying public numeric fields.

The first full workspace attempt exposes a real delayed-AOE regression:
encrypted TCP kills three mobs and records three task credits, but emits zero
progression packets and persists zero power gain. Command responses have
authentic observations, whereas World.advance_time did not issue them for
actual delayed releases. The additional World test receives two actual hits
at the unchanged 2000ms release boundary but zero receipts before the fix.
Tick batches now issue observations after mutation just as direct command
responses do. The existing E2E requirement of three progression packets and
three task credits is unchanged; no unauthenticated reward fallback is added.

## Fresh original Java reward oracle

The generated reference executes unchanged Boss.die(Player), base Boss.reward,
12H Mabu.reward, Player.isPl/sendMessage, event hunt addition and the complete
original TaskService boss-task dispatcher. It also embeds the complete original
FightMabu class and unchanged power/menu/notice methods and required constants.
Thirteen source files yield 80 source/member records and 13 executed methods.
Original Java files remain read-only.

`mabu_reward_java.tsv` contains 4800 cases: 3840 Mabu and 960 base cases. It
covers five player maps, two flags, eight roles, signed point/percent boundaries
and four explicit random tapes. Every Java death receives an original Player
and has a separate same-ID successor that must remain untouched. The original
method forwards the passed Player; it does not remap a pet to its master.
The fixture SHA256 is
`33B9EB11A168D40164A181C953E6CCD05A33AF53F91C88F9BF1EE9086DC8F19C`.

Adapters supply the Player/session shell, deterministic random tape, item
construction/drop transport, terrain and task completion. Original task
dispatch executes, but doneTask records its target and returns false. Terrain
records its requested coordinates and returns the requested height. Packet
bytes come from DataOutputStream. These adapters do not prove constructors,
live NPC/pet routing, actual task completion, DAO or database persistence. The
NPC shell in this oracle has a session; its base notice is not silently removed.

The Rust drop planner checks all 3840 original random request sequences, drop
coordinates/options and terrain arguments. Java reevaluates nextInt(2,3) on
every loop condition and draws nextInt(-50,50) even for index zero. Ground
queries use the original boss X and Y minus 24 on every item. The option uses
the pre-change percent plus 30 with Java int wrapping, before the 25-point
callback resets percent. Standard in-game short coordinates are covered; the
entire Java int location domain and Java random seed algorithm are not proven.
The base notice encoder matches all 960 original packet rows; actual human
Runtime delivery has a separate encrypted TCP control.

The old-loop behavioral red compares Rust positions 264/300 at height 336
against Java 300/350 at height 312. The actual drop attachment control also
checks that registered 12H Mabu uses one contextual reward rather than both
the stateless legacy placeholder and the current run reward. It checks old
percent options before point reset, owner, first-item X and the real terrain.
Drop ownership/replay and the unregistered stateless fallback remain separate
open issues; the planner alone is not a complete reward-lifecycle proof.

## Current-tree acceptance

Two independent unchanged-tree rounds, final-round-1 and final-round-2, are
accepted by `target/java-parity/combat-reward-validation/final-proof.json`.
Each round has 1327 passed, zero failed, 12 ignored and 35 suites per
round, with Runtime399 and World325 unit plus one World integration test.
All 23 gates return zero in each round, with 11 freshly compiled Java families,
15795 reference cases; 22 compiled directories are distinct across both rounds.
All 401 discovered Rust/Cargo/TSV/named-verifier hashes match four snapshots and
the current inventory. Clippy remains at 21 baseline/current with zero new diagnostics;
the 50ms E2E threshold is unchanged. One outer test worker does not disable
the tests' internal concurrency and does not certify default-parallel timing.

## Explicitly remaining scope

Other PID-based drops, rankings, tasks, pet progress and pet rewards still need
allocation/replay proofs. Detached original-actor settlement, pet attribution,
complete reward subclass dispatch and final generic reply enqueue are open.
The persisted BHM-field mapping and Java int hunt-counter overflow are not
certified by the fixed starting hunt count of 40 in this oracle.
Target allocation/boss episode, stat/buff/selection revisions and deadlines,
same-run UI ordering, recharge/delayed skill state, NPC/map arrival, companion,
egg/hold/fusion/HTVV, event/admin/RNG, slow-I/O admission/persistence/liveDB/DAO,
default-parallel performance and F01/F05/F07/F11 are not closed by this stage.
No original Java edit, live application server/database, commit/branch/reset,
subagent, lint allowance or whole-repository formatting is used.
