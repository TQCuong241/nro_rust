# Source-owned combat intent before World mutation

This stage freezes the actual World publication source, its membership, the
combat scope source/value (including an unbound scope), and the complete command
body before an attack or skill selection enters the World queue. The opaque
action is source-owned and single-use; clones share one receipt. World rejects
replacement actors, returned memberships and rebound scopes before applying
the supplied combat profile or mutating a target.

## Genuine failures and focused checks

The pre-fix Runtime matrix captures a request before four actual transitions:
new SID, reused SID, same-actor map roundtrip and same-actor new Mabu run. The
fixture moves the returned player back into range. All four stale requests
formerly damage the real registered one-HP boss, update the successor profile
and award 25 points/home state. A valid current source remains able to attack.
Evidence is `target/java-parity/combat-intent-validation/intent-source-position-red.log`.
The earlier out-of-range roundtrip and a missing-import compile failure are not
the behavioral reproduction.

A separate World callback test detects membership retirement completing while
the mutation callback is still held. The corrected red has eight passing
controls and exactly one failed lease assertion. The scope and membership
leases now stay held through the raw command callback, and the receipt is
consumed before execution, including when raw execution returns an error.
The first new test compile error and incorrect per-attack stamina fixture are
recorded separately; the corrected fixture uses the unchanged Java-compatible
500-attacks-per-stamina boundary. No gameplay threshold is weakened.

Nine focused World tests cover twelve current bound/unbound commands, thirty-six
retired/rebound transitions with fresh current controls, complete non-focus
payload sealing, foreign/unsupported/nested commands, successful and failed
clone replay, two actual callback leases and the real World worker. Six Runtime
tests cover source/run replacement, stale skill selection, missing/forged/cache-
mismatched publication sources without default profiles, clone reward/packet
silence, and valid mob/non-focus requests reaching encrypted loopback TCP.
The focused tests and the full World suite pass before final certification.

## Java evidence and acceptance

The final verifier freshly executes the ten existing extracted-original Java
families, 10995 cases per round, in twenty distinct compiled directories. Their
frozen fixtures remain equal after the combat-intent changes.
It does not execute the complete original SkillService dispatcher and does not
prove new direct Java dispatcher, target-type or request-lifetime parity.

Two independent unchanged-tree final rounds are accepted: 1308 passed, zero
failed, 12 ignored and 35 suites each, including Runtime387 and World318 unit
plus one integration test. All 22 gates return zero in each round. Clippy stays
at 21 baseline/current with zero new diagnostics; the initial two new warnings
were corrected without allowances. All 395 discovered Rust/Cargo/TSV/named
reference-script hashes match four snapshots and the current inventory.
FightMabu and Mabu-home original source/member records match both rounds,
before/after regeneration and current originals. The acceptance record is
`target/java-parity/combat-intent-validation/final-proof.json`, written by the
successful independent aggregate verifier; `goal_complete=false`.

One outer test worker preserves internal concurrency tests and the unchanged
50ms E2E gate; default-parallel performance is unproven. No code/test/fixture or
named verifier changes follow acceptance; only this document and the journal.

## Remaining scope

The action freezes source authority and command fields, not target allocation,
boss episode, current World-selected-skill/stat/buff revision or effect deadline.
Same-run UI ordering, delayed special-skill state and recharge internals remain
open. A valid World attack can still race source replacement before raw PID
reward/drop/task/cache paths consume its result. Generic returned replies have
no new final-network-enqueue proof. Full original NPC/map arrival, companion,
egg, hold, fusion, HTVV, event/admin/RNG and slow-I/O persistence/admission/live
DB/DAO paths remain unproven, as do F01/F05/F07/F11. No original Java, live server,
live DB, branch, commit, reset or whole-repository formatting is changed.
This bounded stage does not establish that all errors are fixed.
