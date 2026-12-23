# Executed FightMabu arithmetic, packets and automatic descent menus

This stage follows the accepted 1282-test combat-observation stage. That earlier
proof is historical and does not certify these later changes. The full goal is
still active; no full Java server, database or gameplay equivalence is claimed.

## Original Java oracle

`target/java-parity/mabu-fight-validation/GENERATE.ps1` extracts the complete
unchanged `player/FightMabu.java` class member, including constructor, fields,
changePoint, changePercentPoint and clear, plus seven supporting original methods
and two NPC constants from seven original files. Bodies are not rewritten.
The class member runs as an inner class in a standalone reference wrapper.
Original MapService.isMapMaBu, Service.SendPowerInfo/SendPercentPowerInfo,
MajinBuuService.xuongTangDuoi, NpcService.createMenuConMeo/createMenu and
Player.sendMessage execute against explicit player-shell and recording-session
adapters. DataOutputStream writes the actual signed-short/UTF payload bytes.
The deterministic Util.nextInt adapter checks the original range 2..5 and records
calls; all four divisor outcomes are tested. This is not Java RNG equivalence.

The frozen `mabu_fight_java.tsv` is produced only by actual Java execution.
There are 5616 independent rows: 3024 point, 2016 percent and 576 clear cases,
plus 24 dependent steps across four mixed sequences. They cover maps113..121,
flags8/9/10, signed-byte deltas, Java int wraparound, both signed-short boundaries,
conditional random calls, TL-only point output, percent output, avatar choice,
automatic menu index2007 and preservation of percent/menu when clear is called.
Each Java call also keeps a separately allocated same-ID Player untouched.
Verification freshly compiles the reference, compares the frozen bytes exactly,
regenerates and checks original source/member hashes before and after execution.

## Behavioral evidence and changes

`current-kill-java-red.log` reproduces a real current-owner World boss death whose
Rust output incorrectly adds a percent-zero frame and a custom notice instead
of Java's TL followed by automatic cat menu. `signed-short-java-red.log` shows
negative short values clamped to zero. `int-width-java-red.log` shows32767+25
saturating at32767 instead of retaining Java int32792. All three contain genuine
behavioral failures, not compilation errors. `fight-focused-first.log` instead
has four invalid fixture-name failures with 28 passing controls; shorter valid
names fix the fixture without relaxing admission or assertions.

Mabu counters are now i32 with wrapping byte additions. Only encoding narrows
to signed short; encoders no longer clamp signed point/percent data. Point calls
reset percent internally but send only TL, then the exact flag-dependent cat
menu when eligible. Percent calls invoke a divisor only after the signed result
exceeds100. Clear changes points only. Production admission uses the same zeroed
constructor and floor progression uses the same clear operation. The Mabu drop
option's int+30 arithmetic also wraps, but its broader reward authority/order is
not certified here.

The existing combat provenance/run/replay fences are retained. Goku/Cadic
registered canonical IDs route eligible hits to point+1; other boss hits route
to percent+1. Real World responses reach encrypted TCP with Java reference bytes
under an explicit entropy-time adapter, including silent replay and zero-result
receipt claiming. These tests do NOT execute complete original Java injured
methods, pet reward attribution, boss generation or random probability streams.
Original Mabu.reward source inspection confirms goHome=true/timeGohome=30;
full reward/drop/task execution remains outside this oracle.

Automatic menus install a ticket only inside the owner/observation publication
callback. The ticket binds exact actor owner, run and original observation; final
send holds scheduled state, sessions and scope/source leases. New admission
removes old tickets for that PID or SID. Retiring a matching owner/run cleans its
tickets without deleting a successor's. Actual cat-menu confirmation can descend
the current run; real map roundtrip, same-actor run rebind and new/reused-SID
controls cannot use old tickets. Descent rechecks the bound run before the owned
World action. This is not a proof of the remaining check-to-action/run-rebind
window or the generic returned Vec-to-network final enqueue window.

## Validation and remaining scope

The focused Mabu suite passes33 tests after the fixture correction. Two independent
full final rounds are accepted with1293 passed, zero failed,12 ignored and35 suites
each, including Runtime381 and World309 unit plus one integration test. All22
gates return zero in each round. Clippy remains21 baseline/current with zero new
diagnostics. Four source snapshots and the current discovered inventory match
all392 Rust/Cargo/TSV/reference-script hashes. The acceptance record is
`target/java-parity/mabu-fight-validation/final-proof.json`; `goal_complete=false`.

The verifier retains one outer worker, all internal concurrency tests and the
unchanged50ms E2E threshold. Ten Java families freshly execute10995 cases per
round: the older5355 plus5640 FightMabu cases, in20 distinct fresh directories.
FightMabu and Mabu-home original source/member records are identical across both
rounds and before/after regeneration. This does not certify default-parallel
timing or later code/test/fixture changes; only documents and the journal are
updated after acceptance.

Remaining work includes original map arrival/known entities, full NPC selectors
and avatar/flag lifetime, same-run UI ordering, attack intent and menu check-to-
action fencing, other raw PID combat/reward/drop paths, companion/egg/hold/fusion/
HTVV attribution, full event/admin/RNG behavior, persistence/admission during slow
I/O, liveDB/DAO, default-parallel performance and F01/F05/F07/F11. A bounded green
oracle and test suite do not prove all errors fixed or all Java behavior equal.

Read-only follow-up inspection identifies raw AttackMobWithState,
AttackPlayerWithState and special-skill execution still entering World without
the owned action wrapper; stale intent may act before response provenance exists.
Original Osin's map52 opening clears points only, and ChangeMapService has its
own arrival clear/power/menu and actor-lived counter rules. These require genuine
intent/admission/arrival reproductions and an executed original oracle; the
constructor and per-call FightMabu rows do not substitute for that lifecycle.
