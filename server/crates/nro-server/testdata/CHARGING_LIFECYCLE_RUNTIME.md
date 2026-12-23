# Runtime charging lifecycle comparison

The unchanged `charging_runtime_incoming_controller_lifecycle_matches_original_java`
comparison reproduces 5460 state/packet differences before the production fix
and zero afterward across all 168 original scenarios and 2730 observations.
It compares twelve fields including max/current vitals, retained charge count,
active/control flags, cooldown changes and clock-relative writes, and ordered
packet bytes delivered to owner, same-zone peer and another-zone observer.

The native request uses actual encrypted TCP input command -45, the real network
decoder, `RuntimeHandler.handle`, real runtime/world state and outbound queues.
All recipients use actual encrypted TCP delivery and independent decoding.
An incoming same-session marker follows the skill request as a FIFO barrier;
tick outputs use genuine outbound markers. Native full-scenario retry is only
for a widened real controller clock window, never for a behavioral mismatch.
All 280 accepted native controller windows have identical before/after clocks.
The assertion file is byte-unchanged from the behavioral red through green.

The fix follows the actual source lifecycle rather than treating charging as
an isolated timer: ready retriggers stop and reset an active charge before
restarting, blocked retriggers do nothing, status 3 still starts this type-3
skill, and full/dead starts are left to the next updater to stop. Early updater
stops reset then increment the source count to one; maximum-tick stops reset
to zero. A later start retains an inactive count, preserving its recovery/chat
phase. An explicitly injected active count ten is left untouched by updating,
as in the original outer branch. A successful use sends the owner -30
subcommand 4 HP/MP/money packet and writes actual cooldown time minus one.

The original fixture retains 10248 raw deliveries. The compared native
projection contains 8092 deliveries, including all 252 owner subcommand 4
packets, and excludes exactly the 2156 surrounding owner updater command 43
packets. Native and source projection SHA256:
`4FD27DCDFA9EBAB3DFFDC771D7A8EDD9A33349836F072DBA54C0AC58AA5E91FE`.

Native stun inputs use a real world solar flare and inspect the actual world
control result. Input clearing reconstructs the world actor and binds its
genuine publication authorization. The native input duration is 903 seconds
versus source input 6000 seconds; both remain active through these short
scenarios. Expiration-duration equivalence is explicitly not claimed. There
is no mutation of private control fields or filtered-out stun scenario.

Sessions are preactivated input fixtures mapped to real native TCP connections;
login/account bootstrapping is not under comparison. Runtime ticks are explicitly
scheduled from the actual last tick, so production live scheduler equivalence,
the complete owner updater (including command 43), source socket construction,
factory/JDBC and persistence are still outside this proof. The 1459-test native
checkpoint retains the same twelve ignored tests and no new lint diagnostics.

All original, rejected setup, behavioral red, green and native regression
artifacts are retained under `target/java-parity/charging-lifecycle-validation`.
This is a bounded lifecycle proof, not a claim that the overall goal is complete.
