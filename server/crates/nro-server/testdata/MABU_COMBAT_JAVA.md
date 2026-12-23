# Mabu combat observations, run binding and replay integrity

This stage follows the accepted 1269-test Mabu-home baseline. The older proof
does not validate these changes. The full goal remains active, including actual
Java progression, NPC flow, database behavior and generic request/reply lifetime.

## Reproductions

`target/java-parity/mabu-combat-validation/source-reward-red.log` contains three
behavioral failures using actual World boss attacks: a held death rewards a
same-ID successor, a cloned response awards the same death again, and a changed
damage payload invents a death reward. The genuine current-owner control passes.
Old/new allocations are admitted through World; Mabu records/registrations and
the one-HP test boss are explicit test adapters rather than full event admission.

`source-reward-first-check.log` is a compile-time caller mismatch, not a product
defect. `source-reward-first-green.log`, despite its name, contains two failures
of valid current-owner controls: a context initialized with sequence zero was
incorrectly rejected. `seal_current` now atomically snapshots and seals the live
membership without issuing a fake movement epoch. The controls are retained.
`world-observation-focused.log` contains fixture SkillNotSelected failures; the
fixture now uses an existing fighter with a real skill, without relaxing combat.

`same-run-red.log` and `source-run-scoped-focused.log` hit a fixture name-length
error, not the intended gameplay assertion. The valid-name run-guard ablation
in `run-guard-ablation-red.log` deliberately removes only the cache/run predicate
and reproduces a reward crossing into a same-actor new cache. The original source
hash is restored, and `run-guard-restored-green.log` passes. This is a controlled
guard-necessity experiment, not an unmodified-baseline production reproduction.

## Source and run authority

World adds non-wire PlayerCombatObserved records for six outgoing combat event
shapes: player/pet boss hits, player/pet player hits, egg boss kills and egg player
hits. Each private immutable record freezes the full original event, source
actor/session/membership, original boss canonical ID and combat scope. Numeric
PID lookup alone cannot mint a record. Encoders emit no packet for the metadata.
Tampered/absent event data and mismatched canonical registrations are rejected.

Mabu admission allocates a fresh run, publishes its cache and binds its opaque
combat scope using an owned serialized World action. Event callbacks require
that exact actor owner AND run identity. Private scope/source leases remain held
through mutation; shared per-event receipts prevent clone/replay from repeating
the hit or kill consumer, while distinct legitimate event records remain usable.
Rejecting an invalid or unavailable consumer does not consume a valid retry.

Lock order is scheduled state, sessions, observation receipt/scope, publication
sources and outbound. Leased callbacks only mutate protected state/build packets;
they must not reenter World or publication/scope locks. No World wait occurs while
the scheduled/session cache locks remain held during admission binding.

Queued progression replies carry the original observation and exact owner.
Reliable sends recheck the current run while keeping its registry locked, then
hold both scope/source leases through enqueue. Same-actor map roundtrips, new/reused
SID replacement and scope rebinding cannot reuse the older authority. Direct
RPC reply construction uses the same checks, but the generic returned Vec to
the network handler still has an unverified final handoff window; this stage
does not claim it solved that broader request/reply-lifetime issue.

## Validation scope

Current regressions cover real boss kills, current-owner encrypted TCP output,
no metadata frames, no clone rewards, altered/missing payload authority, canonical
registration mismatch, same-actor new cache, returned-map replies and retry.
World tests separately cover callback/source leases, scope leases, ownership
replacement/reused SID, roundtrip membership, rejected foreign scope commands,
independent consumers and absence of false membership epochs.

Two independent final rounds are accepted with 1282 passed, zero failed,
12 ignored and 35 suites each, including Runtime370 and World309 unit plus one
integration test. Each round passes all 21 gates. Four source snapshots and the
current discovered inventory match all 388 Rust/Cargo/TSV/reference-script hashes.
Clippy remains at 21 baseline/current diagnostics with zero new diagnostics.
The acceptance record is `target/java-parity/mabu-combat-validation/final-proof.json`;
it explicitly retains `goal_complete=false`.

The verifier keeps one outer test worker, the existing internal concurrency tests
and unchanged 50 ms E2E threshold. Nine Java families freshly execute 5355 cases
per round in 18 distinct fresh directories. These include the 1038-row goHome
corpus; its original source/member records are unchanged across both rounds and
before/after regeneration. They do NOT execute the new combat receipt model or
full original FightMabu progression. This is a bounded accepted stage, not a
certificate for later source changes or default-parallel timing.

Remaining Java mismatches need their own executed oracle: FightMabu uses Java
int counters and per-call point/percent packets/automatic NPC dialogue; the Rust
counter saturation and progression/NPC behavior have not yet been certified.
Source inspection also finds different Goku/Cadic hit-point rules. Admin closing,
random flag/progress behavior, full boss/arena generation, all other reward/drop
and raw combat/request paths, latest UI ordering within one unchanged run,
generic returned-reply enqueue, slow-I/O persistence/admission metadata, real
DB/DAO, default-parallel performance and F01/F05/F07/F11 remain open. Neither a
green bounded suite nor source inspection proves the whole Java server matches.
