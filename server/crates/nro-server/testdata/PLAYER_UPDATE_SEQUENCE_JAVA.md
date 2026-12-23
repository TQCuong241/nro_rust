# Actual Java owner update and home-map sequence

The two immutable original runs under
`target/java-parity/player-update-sequence-validation` compile all 559 unchanged
original Java sources against the unchanged original library using JDK 17.
They execute the actual Controller command -45, SkillService and Player.update.
Both runs produce byte-identical `player_update_sequence_java.tsv`:
`1CF53FD0775FA172E5D5EE19094D1E9677290E9F7DD115057637BDDDF193F0BE`.

The matrix has 672 scenarios, 10920 observations, 1120 incoming requests and
8624 explicit owner updates: seven actual charging levels, two pet scenes,
twelve lifecycle profiles and map 0 plus each home map 21, 22 and 23. Inputs
are actual task metadata task 0/index 2/count 0 and empty waypoint lists.
The appended fixture columns make those task and map inputs explicit.

All 12096 packet deliveries remain in the fixture, including 2156 owner task
updates (command 43) and 1008 currency/vitals replies. No source packet is
filtered. The source invokes owner/pet points and armor only in the 2156
ordinary-map updates, not in the 6468 home-map updates. Actual elapsed-zero
clock witnesses cover 4312 point calls and 2156 armor calls. Actual source
controller windows are observed, not replaced with a clock stub; a whole
scenario is retried only for a widened measurement window.

This is a bounded stepped updater matrix, not a live Player.run scheduler
measurement. Source recording sessions are transport doubles allocated through
the retained helper, not the original socket constructor. Source initialization
starts and observes the actual transaction worker; the owned JVM exits only
after measurement. Original factory/JDBC, full asynchronous lifecycle, all
Player.update branches and control-expiry equivalence remain unproved.
