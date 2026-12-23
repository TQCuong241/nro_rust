# Retained ordinary-pet fusion against original Java

The frozen `pet_fusion_java.tsv` contains 16 offline observations from the
main Java tree at `src_nro/src`. Four cases
(unchanged, hidden hit, hidden death, already dead), normal versus Porata,
and initial FOLLOW versus stationary GOHOME cover the control-flow boundary.
The Java source files are never edited and no game server or database runs.

## Executed source and adapters

`target/java-parity/pet-fusion-validation/GENERATE.ps1` extracts 38 original
members from Player, Pet, NPoint, Fusion, ConstPlayer and Util. Method bodies
are copied without rewriting: isDie, fusion, unFusion, joinMapMaster,
fusionGogeta, fusionEffect, setHp, subHP, setFullHpMp, Fusion's constructor
and update, and Util.canDoWithTime. Full-file and member LF SHA-256 records
are stored separately from the generated reference. Fresh verification
records hashes both before and after compilation/execution.

Player holders, map routing, inventory, network/service calls, calPoint,
random position, and notice formatting are offline adapters. fusionEffect
uses the original Java body with JDK DataOutputStream to produce actual
payload bytes; it does not send network packets. Empty costumes exercise
the ordinary fusionGogeta guard, not special-costume behaviour.

The harness captures normal type 4 with a timer and Porata type 6 without
one. It then forces a normal deadline into the past, executes the original
Fusion.update, asserts normal unfusion and the absence of Porata expiry,
and explicitly unFuses Porata. Util's elapsed-time comparison is original
source, not an always-true stub. It does not test real ten-minute waiting.

SubHP runs on the retained child after it becomes hidden. Fusion refills
the master only; unfusion keeps the child's HP/MP and reference. A hidden
dead child still exits fusion into PROTECT but joinMapMaster does not join
it. An already-dead child cannot begin either kind of fusion.

## Rust checks and production boundary

The services regression compares type, timer selection, unchanged child
HP/MP, final status and actual effect payload bytes for every frozen row.
Its master-full assertion is not a comparison of full calPoint formulas:
that Java dependency is an adapter. The world regression compares retained
identity/vitals and join counts, including hidden mutation and death.
Initial stationary GOHOME and hidden subHP inputs are fixture adapters,
not tests of the asynchronous Java goHome thread or full inherited injury.

Fusion now moves the existing WorldPet into detached storage instead of
discarding it and rebuilding a stale snapshot. Atomic fusion/restore
commands roll back on actor mismatch or world failure. Restoration keeps
authoritative HP/MP and the cooldown of the same slot/skill identity;
replacing the skill identity resets that slot's clock. Java skill-clock
preservation is source-inspected at map exit, not covered by the TSV oracle.

PetStateObserved carries exact actor, owner session, source zone and world
emission sequence. Runtime captures authoritative child state before
committing a parent fusion/unfusion candidate, guards HP/MP independently,
and ignores older snapshots or another child's snapshot. Presence and
source-state sequences remain separate. Scheduler/session locks have one
order, and a session-local fusion generation rejects obsolete expiry/retry
callbacks even when the current child is the same reference.

Porata toggles type 6, has no normal expiry schedule, and shares the Java
strict greater-than-5000ms unfusion cooldown. A dead child may finish fusion.
Loaded Porata clears stale normal-duration metadata, and client-ready/
presence effects keep type 6. Standard Porata
outfits use the original Player.idOutfitFusion row (383,384,385 for Earth/
Saiyan; 391,392,393 for Namek). This outfit mapping is source-backed, not an
executed differential test of the complete Player.getHead/getBody/getLeg.

Runtime regressions use actual handler/world commands, delayed world sync
replies, generation changes, loaded Porata, and MemoryPlayerRepository saves.
The earlier 28-row alias oracle remains an alias oracle: its left/return
adapters use remove/register with preserved identity rather than pretending
those labels execute Java fusion. This separate 16-row oracle covers actual
Java fusion control.

## Reproduction and limits

From the Rust workspace run
`target/java-parity/pet-fusion-validation/VERIFY_JAVA.ps1` for a fresh class
directory, Java compile/run and exact frozen-fixture comparison without
rewriting the fixture. `VERIFY_RUST.ps1` runs workspace/docs, core/domain
Clippy, the skill probe, bootstrap check, parser/manifest checks, whitespace,
the new-warning comparator and fresh fusion/alias/boss Java verification.
Earlier accepted actor/home/movement logs are not overwritten.

This is not all Java parity. Legacy pet injury, skill MP and progression
events still lack full actor/source-sequence coverage; broader outbound
presence ordering is open. Hidden-pet death revival (>50s in Java), offline/
map113 join geometry, full fusion calPoint/stat modifiers, all timed effects,
special costumes/Porata2, real database persistence and multi-client packet
traces remain unverified. Wider boss, dungeon, Mabu and AOE scopes remain
open; F01/F05/F07/F11 are not closed by these tests.
