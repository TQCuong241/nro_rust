# Ordinary pet retirement and replacement: Java evidence boundaries

This follow-up repairs two observed gaps in context-stamped publication:
the outgoing child was rejected after binding its same-ID successor, and
ordinary offline-map exits incorrectly retained broadcast recipients.
It is not a claim of complete known-entity, concurrency or gameplay parity.

## Red evidence and bounded replacement authorization

With the previous current-owner-only admission guard restored temporarily,
the unchanged final normal-map TCP fixture receives -5 when -6 is expected.
That guard is restored to the new receipt-aware implementation immediately
after the controlled red run, including when the test fails. Evidence is
`replacement-normal-old-guard-red.log`. The earliest exploratory TCP probe
used the default offline home map; it is retained but is not proof of
normal-map Java departure parity.
The source-level offline regression fails with a nonempty recipient set
for an ordinary PetLeft in a type-1 map. Both original failures remain
under `target/java-parity/pet-retirement-validation`.

Before rebinding the child, Runtime captures the actual successful World
replacement's departure context while the previous actor is still owned.
The receipt requires that exact actor allocation, owner session, negative
child ID, source zone, departure/event sequence and hidden-presence stamp,
followed by the incoming actor's genuine Joined context. It is held by the
new PetActorState as a shared immutable receipt, bounded to one predecessor
per current child rather than enlarging every inline session variant. An
unrelated departure, forged context, absent successor or later replacement
does not receive an ownership exception. It is ephemeral, not DAO data.

Filtering requires the matching accepted successor in the same response;
retirement does not mutate the new child's HP, status or presence clocks.
Final publication rechecks the receipt and the current actor cohort while
holding the existing session/outbound locks through reliable enqueue.
It preserves multiple valid transitions rather than retaining only the
final join. A newer source-presence transition outside the response makes
an old replacement reply ineligible. Per-recipient sequence watermarks
also span actor changes, so a replayed old departure cannot delete the
already-published successor. Excluded recipients can receive their own
unsent complete batch without replaying it to earlier recipients.

World clears ordinary PetLeft recipients for offline/type-1 source maps
at the common command/tick stamping boundary, while still recording the
real source transition. This applies to removal, replacement, fusion,
owner departure, relocation and GoHome ticks. A raw encoder may retain a
TargetedMessage with an empty recipient list; that is not a queued packet.
Normal-map departure remains -6 with an int32 Java-cast child ID, before
the successor's -5/flag/death initialization messages.

## Executed original Java

The new reference extracts ten original methods and two original constant
fields from nine original files without rewriting their bodies: both
PetService.changeNormalPet overloads, ChangeMapService.exitMap,
Service.sendMessAnotherNotMeInMap, MapService.isMapOffline, Zone.getPlayers
and removePlayer, Player.sendMessage and isPl, Pet.dispose, NON_FUSION and
MAP_OFFLINE. Full-file/member LF-normalized SHA256 fingerprints are checked
before and after every fresh Java compilation/run.

The 48 frozen observations cover normal versus offline map classification,
three negative IDs including int32 overflow, explicit versus implicit
gender overloads, fused versus unfused entry, and two retained power limits.
On normal maps both real-player receiver sessions receive exactly one -6
before disposal/creation; offline maps have no departure packet. Original
Pet.dispose executes its additional exitMap call without a duplicate send.
The Rust service differential compares all 24 normal-map packet payloads
and recipient lists; all 24 offline rows are reference-checked, and actual
World/TCP tests separately prove suppression instead of claiming that a
standalone packet encoder knows map classification.

Creation, Pet.unFusion and superclass Player.dispose are declared offline
adapters. Creation records a marker and asserts prior nulling/disposal;
it does not execute the random pet constructor or manufacture a successor
wire initializer. The superclass adapter clears zone/records disposal;
the original Player.dispose body is not executed by this reference.
Field/session providers, inactive PVP/clan/effect/black-ball dependencies
and message cleanup are adapters. The real DataOutputStream handles the
original exitMap int32 write. No Java network server, database, account,
map thread, RNG or full fusion flow is run by these observations.

## Regression and reproduction

Seven new runtime regressions cover replacement wire order, partial and
duplicate recipients, eight malformed departure contexts, unpaired
departure rejection, later same-actor return, later replacement, a
four-transition cohort, and actual offline-map TCP publication. The shared
module has eighteen tests, seventeen using encrypted localhost TCP and one
context-only test. The World regression exercises six command/tick exits
under both source map types. A new service regression checks the frozen
departure bytes and executed reference chronology.

Earlier departure/death/race fixtures now explicitly use normal map 0;
their default player factory had selected offline home map 21. The offline
fixture remains map 21 and asserts its catalog type. No identity guard was
relaxed to accommodate those fixture corrections.

```powershell
pwsh -NoProfile -File target/java-parity/pet-retirement-validation/VERIFY_RUST.ps1
```

The gate keeps all prior workspace/docs/Clippy/probe/bootstrap/parser/
manifest/whitespace/source-inspection checks and freshly regenerates the
presence, fusion, alias, boss and new retirement Java references.

## Verified gates on October 5, 2026 UTC+7

Two independent final gates (rounds two and three) exit zero with 1,213
passed, zero failed, twelve ignored and thirty-five suites. World has 296
unit tests plus one integration test, server library 315, and services 273
with four ignored. Both retain twenty-one baseline Clippy diagnostics and
zero new diagnostics. The first gate's new large-session-variant warning
is fixed through shared immutable receipt indirection, not suppression;
the unsuccessful first evidence is preserved separately.

Both fresh-verify all 48 retirement, 54 presence, 16 fusion, 28 alias and
4,063 boss observations with unchanged original Java fingerprints.
Workspace/docs, core/domain Clippy, probe (168 accepted, zero rejected),
offline bootstrap, eleven parser tests, manifest, scoped whitespace and
source-inspection checks pass. Accepted second-gate logs are preserved as
`second-gate-verified-*`; the final third gate uses `verified-*`.

## Open scope

The replacement receipts in this slice authorize successful replacement
batches. Owner removal/disconnect and admitted HTVV after loss of the
binding now have separate World-issued authorization and executed
evidence in `PET_DEPARTURE_JAVA.md`; this does not prove every logout
command race or full Java HTVV admission/timing.
Direct map-arrival/presence streams still need a shared complete
known-entity ledger, damage-before-initializer prevention and same-area
clear-map replay tracking. Full initializer freshness, legacy non-boss
HP/MP/attack/progression/movement/effects, full fusion stats/calPoint,
dead revival, map113 geometry, special costumes, DAO/DB and broader
multi-client gameplay remain open. Mutex-held encoding has not been
stress-benchmarked. F01/F05/F07/F11 and the overall user goal stay open.
