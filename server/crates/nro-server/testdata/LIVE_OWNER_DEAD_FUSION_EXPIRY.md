# Natural owner-loop expiry with a dead fused pet

This comparison executes the original Java `Player.start` / `Player.run`, full
`Player.update`, `ItemTime.update`, `Fusion.update`, and controller. The native
side runs the real global worker and encrypted incoming/outgoing TCP transport.
Neither side calls owner updates directly, stubs clocks, or forces owner deadlines.

The frozen matrix contains 112 cases: all seven charging levels, maps 0/21/22/23,
request delays of 100/750 ms, and fusion expiry inputs of 250/1250 ms. Blood and
Energy are both enabled and expire at 250 ms. The fused pet is hidden and has zero
HP. Each case observes three naturally scheduled callbacks and retains all raw
packet payloads in delivery order, including any unexpected outside-zone packets.

The 29 source fields include initial/final points and vitals, charging state,
item flags, fusion type, pet status/HP, last-unfusion presence, actor presence,
and owner/peer packets. The native capture adds outside-zone packets. Continuous
read-only observation records item/fusion clears against actual owner callbacks.
Cadence windows remain 490-850 ms initially and 990-1200 ms thereafter.

Two accepted original runs have 336 item callbacks, 84 original fusion calls,
28 transitions, 112 full-update completion witnesses, 1162 packet deliveries,
280 point packets, and 84 task packets per run. Their raw fixture SHA256 is
`D2A5E4D9BA8F455E9945201842D771A3176B22CE283BFE0D301C40068117A5A0`.

Before the production fix, the complete native run has 686 field mismatches,
112 temporal mismatches, and 2002 deliveries. Its immutable evidence and original
production snapshots are sealed under
`target/java-parity/live-owner-fusion-expiry-validation`.

Original Java expires normal fusion after point/charging updates and before task
updates, only outside home maps. A dead pet does not join the master's map. The
fix moves scheduled fusion expiry into that owner phase, preserves strict
millisecond deadline semantics, retains fusion at home, and updates owner combat
without materializing a dead pet. The component expiry test changes only its
phase invocation; all original state, packet, and deadline assertions remain.

The frozen native comparison SHA256 is
`E65B93012BF1ACE61DCBF33D702D85866F0A4E5B3AD6196019BB7D9CBF3BDBA2`.
Executed drivers, rejected setup/metadata checks, and all raw rounds are retained.

This scope does not prove living-pet random spawn coordinates, full real pet AI,
the original socket constructor, factory/JDBC, or the entire owner update pipeline.
The Java transport/quiet-pet fixture is explicitly bounded. Green captures,
full-workspace regression, and a fresh original-source rebound are separate
requirements; this matrix alone cannot complete the overall goal.
