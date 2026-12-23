# Original charging controller lifecycle

`charging_lifecycle_java.tsv` is the byte-exact output of two independent JDK17
executions compiling all 559 unchanged original Java sources and the unchanged
original library. SHA256:
`AABFAF41F702834E74B985AAC034F61AAECAE7FA35F8B647AA13D16EC7BFFCB3`.

The reference invokes the real `Controller.onMessage` command -45, real
`SkillService.useSkill`, charging effect and cooldown writers, and the complete
original `Player.update`. It loads all seven charging levels from original
metadata, adds the actual learned selected skill, and raises input power to its
actual catalog requirement. Wallet inputs are gold 2147483648, gems 7, ruby 11,
and client version 231. Ready requests explicitly input last-use zero; blocked
requests retain the last actual controller write.

There are 168 scenarios (12 action profiles, seven actual levels, two fusion
scenes), 2730 observations, 280 actual controller requests, and 2156 full owner
updates. Every accepted controller window has equal real before/after clocks;
the actual cooldown write is observed at that clock minus one. Each update has
two point timer witnesses and one armor witness with exact elapsed-zero clocks.
Whole scenarios with widened real windows are rejected and retried; no clock
stubs or behavioral-result retry is used. Whole owner updater zero-width timing
is not claimed. Raw clocks differ across executions while state and packet
bytes are identical.

All 10248 original packet deliveries are retained in the fixture. A native
charging-only projection may exclude only the 2156 surrounding owner command
43 updater packets; it must retain start/stop, HP/MP/chat and all 252 actual
owner -30 subcommand 4 money/vitals packets. Count ten with charging true is an
explicit injected state, not a claim that normal controller execution reaches it.

Source transport is an allocated recording session, not the actual source
socket constructor. The original transaction worker is started and observed,
but factory/JDBC initialization, production scheduling, passive owner updater
packets and persistence are not established by this evidence.

Pair verification and immutable manifests are preserved under
`target/java-parity/charging-lifecycle-validation`. No broad Java parity or
goal-completion claim follows from this fixture.
