# Live owner active-item expiry comparison

`live_owner_active_items_java.tsv` is an unfiltered recording from the original
Java `Player.start`, inherited `Player.run`, full `Player.update`,
`ItemTime.update`, and Controller charging request. Two independent source runs
compile all 559 unchanged Java sources with the original library and JDK 17.
Their state and packet fixtures are byte-identical.

## Bounded matrix

- 64 cases: no item, Blood, Energy, and both items; visible/hidden pet scenes;
  maps 0, 21, 22, and 23; requests after 100 ms and 750 ms.
- Charging skill level 1, initial item duration 250 ms, three natural owner
  callbacks per case. The observer does not call the owner update, move its
  deadline, or replace either runtime clock.
- The Java recorder waits for the third full update to complete, witnesses the
  inherited run loop sleeping, and joins every owned player thread.
- The Rust comparison runs the real global worker and encrypted incoming and
  outgoing transport with materialized actors and FIFO packet barriers.
- Every state field and every owner/peer packet is compared. Outside-zone
  delivery must remain empty; no packets are filtered or normalized away.
- Stored Blood/Energy flags are observed continuously. They must clear during
  the first owner callback, not at an earlier independent scheduler poll.

## Reproduced production defect and fix

The first immutable native run records 60 field mismatches and 64 early flag
clears, with valid observation clocks. It emits 472 deliveries instead of the
source's 424: 64 extra timer-zero messages and 16 missing peer HP messages.
When both items are due, it also drops the source's intermediate Energy-enabled
point packet because clearing Blood implicitly rebases and clears other timers.

The production fix puts legacy item expiry in the owner's ItemTime phase,
before the home-map guard and charging update. Due items are processed in the
original Java order. Logical enabled flags survive until their explicit item
update; each field retains its own timer baseline. A point-producing expiry
publishes the original owner point and visible-peer HP packets, without an
extra legacy timer-zero message. Silent expiry branches remain silent.

Projected remaining-duration APIs continue to age durations for persistence
and timer metadata. Activation explicitly clears already-expired persisted
legacy flags so an offline expired effect cannot remain enabled without a
scheduled expiry. The new domain tests cover independent flags, deadlines,
icons, and activation clearing. The existing Blood component test uses the
owner item phase and retains all its original assertions.

The unchanged live comparison subsequently passes all 64 cases, 192 callbacks,
424 deliveries, 64 owner point packets, 48 owner task packets, and 56 peer HP
packets, with zero field, temporal, or clock mismatches.

## Evidence and limits

Stage artifacts are preserved under
`target/java-parity/live-owner-active-items-validation/`: original runs and pair
proof, sealed native red, production-before snapshots, unchanged native green,
and separately named regression/rebound runs. Executed drivers and rejected
runs are not overwritten. Full workspace validation remains serial, with the
original ignored-test inventory and warning baseline checked independently.

This is not proof of the whole owner pipeline, all charging levels/expiry
phases, timer replacement races, loaded timer registration through the real
constructor, real Java sockets, factory/JDBC parity, or fresh completion of all
historical Java gates. Java uses recording transport doubles. Holy-water
expiry retains its separate existing runtime path and requires its own owner
cadence comparison. No claim that every project error is fixed follows from
this bounded matrix.
