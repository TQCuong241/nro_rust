# Current-child HP ownership against original Java references

The frozen `pet_alias_java.tsv` contains 28 observations from the main Java
tree at `src_nro/src`, compiled and executed offline
with JDK 17.0.12. Four damage inputs (0, 1, 30, 200) cover seven alias cases.
This is an alias/subHP oracle, not a complete Java injury, fusion, login,
map thread, DAO, database, packet, or live-server oracle.

## Executed and adapted boundaries

The generator extracts original Player.id, Player.pet, Player.nPoint,
Pet.master, NPoint.hp declarations, NPoint.setHp, and NPoint.subHP without
rewriting their bodies. The holders' construction, replacement, removal,
new-owner creation, and presence labels are inert harness adapters. In
particular, the left/return cases do not execute Java map or fusion code.
They demonstrate that removing visibility does not replace a reference.
The Rust left/return lifecycle adapters use World remove/register with
preserved identity. The pure reference mutation occurs afterward, just
as in the Java harness, and is represented by a state-only observation
with no recipients, not an old-presence boss attack. Actual fusion is checked separately by the 16-row
executed reference described in `../../nro-world/testdata/PET_FUSION_JAVA.md`;
alias labels must not force already-dead children through a Java fusion.

PlayerDAO's `dataArray.add(player.pet.nPoint.hp)` is recorded as an unexecuted
source expression. Its owner-HP read is reproduced in the offline adapter;
the DAO method itself never runs. Full-file and member SHA-256 records mark
this distinction explicitly. No original Java source is edited.

The Rust differential regression compares current-child HP and identity
for all 28 rows and persists each current owner through
MemoryPlayerRepository. The detached Java object's retained HP and the old
owner's HP are observations of the Java adapter, not a claim that Rust keeps
every disconnected Java object alive. Rust HP inputs in this alias test
are state-observation adapters using the oracle's resulting HP, not real
Java or Rust injury or damage-RNG output.

## Production guards and independent source-path tests

ActorIdentity equality now uses allocation identity, not Arc holder-value
equality. Clones keep the identity; a new same-ID child does not. Production
reward/admin/item/Mabu replacement paths install the expected identity
while holding the owner's session lock, before releasing the command reply.
Fusion restoration and missing-home re-registration reuse the current
child's identity rather than assigning it by a later numeric-ID join event.
Fusion also retains the live WorldPet and captures authoritative HP/MP
before committing the parent snapshot; preserving identity alone is not a
substitute for retaining current child state.

World assigns event sequence numbers when emitting successful command/tick
updates, not when constructing a pet. Joined, Left, StatusChanged,
StateObserved, and BossPetDamaged carry
the source actor, captured owner session, source zone, and sequence. The
owner session remains available when GOHOME damage occurs in an empty home
map away from the owner. Core tests exercise real World relocation and
World.advance_time boss damage, independently of the routing adapters.

Runtime checks exact actor/session ownership again during HP application.
HP ownership is independent of current visibility and recipient count.
A late hit to the same child may update owned HP after a departure while
producing no obsolete damage packet. Hits to an old replaced/reconnected
actor cannot touch the current child or poison its damage-version baseline.

Per-actor HP, MP, status, and presence sequences are separate. Each event
also carries the original source-presence transition sequence. A newer
stamped hit can establish causal presence before its command-stream join
reply is delivered without discarding that still-unseen initializer.
Its initializer HP is refreshed from the newer hit. A later actual return
establishes another source presence and rejects the older join/leave.
Later departures can suppress an earlier hit's packet without throwing
away its owned HP.
These are causal presence-metadata guards, not proof of network-delivered
join/leave ordering across every outbound stream. That wider scope stays open.
Regression coverage also changes the child between filter and apply and
rejects zero/future sessions, zero sequences, and wrong actor identities.

The 54-row executed ordinary-pet packet reference, both initializer paths,
and two-recipient encrypted TCP fixture checks are described separately
in `../../nro-services/testdata/PET_PRESENCE_JAVA.md`. They do not close
the wider concurrent outbound-ordering scope described here.

The context-stamped World publication path now also rechecks ownership
through nonblocking queue insertion and keeps per-recipient publication
watermarks. It preserves valid multi-event response order and rejects
old identity/HP or duplicate publications after filtering/application.
Its ten new runtime regressions, eleven inspected-but-unexecuted Java
members, queue-rejection semantics, and remaining direct-stream/retirement
limits are described in `PET_PUBLICATION_JAVA.md`. This does not imply
complete known-entity or Java concurrent-network ordering.

## Reproduction and scope limits

From the Rust workspace, run
`target/java-parity/pet-actor-validation/VERIFY_JAVA.ps1` for a fresh alias
compile/run and exact frozen-fixture comparison without rewriting it.
`GENERATE.ps1`, `PetAliasReference.java.in`, generated Java, source/member
records, and fresh class directories live in that validation directory.
`VERIFY_BOSS_JAVA.ps1` separately rechecks all five existing boss fixtures;
`VERIFY_RUST.ps1` records workspace/doc/clippy/probe/bootstrap/parser/manifest
and whitespace gates with a warning-delta comparison to the accepted home
baseline, which is not overwritten.

The initial runtime red log fails on fixture name validation and is not
evidence of the routing bug. `runtime-actor-routed-red.log` records both
actual HP assertions (new child incorrectly 70; fused current child
incorrectly 100). `world-identity-red.log` records holder-value equality.
Focused green logs, the 28-row differential, and full gate logs are separate.

This acceptance concerns current-child boss HP ownership and the stamped
presence path, not all actor synchronization. Legacy non-boss pet injury,
vitals/progression events do not yet carry this identity/sequence context.
Fresh world reconstruction across fusion can still require authoritative
HP/stat synchronization beyond preserving identity. Arbitrary concurrent
network sending and all command/tick interactions require wider multi-client
verification. Complete inherited Java injury, isBattu, Mabu producers,
special bosses, PK/RNG manager order, geometry, dungeons, and other previously
open parity areas remain open. The overall repair goal stays active.

## Verified gates on October 4, 2026 UTC / October 5, 2026 UTC+7

The final run records 1,171 passed, zero failed, 12 ignored, and 35 suites:
world 287 unit plus one integration; server library 285; services 270 with
four ignored. Workspace/doc tests, core/domain clippy, skill probe (168
accepted, zero rejected), bootstrap check, 11 parser tests, manifest check,
whitespace check, and warning-delta comparison all exit zero. Clippy retains
21 baseline diagnostics with zero new diagnostics, not zero total warnings.
The first gate run's one new copied/cloned warning is fixed and retained in
`first-clippy-delta.json`; the entire gate batch is rerun afterward.

Fresh executed Java reproduces all 4,063 existing boss observations and the
28 alias observations exactly. The five existing fixture hashes and their
57-member/seven-file records remain unchanged. The separate alias oracle
records seven executed members and one unexecuted DAO read across four
source files, with identical before/after hashes. No Java server, DAO,
database, real account, or live Rust server is run or modified.
