# Original owner updater recovery and gear phase reference

`recovery_gear_phases_java.tsv` is the unchanged state trace from two independent
JDK 17 executions of all 559 original Java sources. Its SHA-256 is
`D2DFD9AF7E1F677192DD0560C0985AA121B5EE16D516C989B2AB41AE9B2A68E2`.

The trace contains 1,280 scenarios and 30,720 observations: 80 recovery option
profiles, owner or pet equipment, visible waiting or hidden fusion-type-2 pets,
all four owner/pet life combinations, and 24 phases. Phases cover equipment
installation/removal/reinstallation without calculation, owner and pet
calculations, repeated cache reads, default timestamp-zero updates, and every
combination of recovery elapsed 29,999/30,000/30,001 ms and armor elapsed
59,999/60,000/60,001 ms.

The original complete `Player.update` executes 15,360 times. Its training-armor
timer invokes original `InventoryService.sendItemBag` and `Service.point` even
when the armor and bag are empty. The resulting owner calculation and private
child calculation occur after owner recovery and before child recovery.
Accumulating flat options 27/28 must not be reset or applied on cache reads.
Changing fusion metadata or recalculating only the child must not replace the
owner's previously calculated fusion contribution until an owner calculation.

The source wrappers delegate to the original implementations and bind only the
timestamp input at each component-call entry. Equality observations require
that the relevant original call finish in the same real millisecond. A failed
window discards and replays the entire scenario. No clock, calculated stats,
template padding, packet normalization, or source getter is substituted.
Owner public calculation counts and child public calculation counts are
observed; the child's private calculation is not instrumented. The second
timestamp-zero phase is an explicit reset, not a new factory lifecycle.

The native test replays the same input actions using real snapshot calculation,
recovery, and public stat getters and compares all 25 state fields on every row.
It orchestrates the observed phase order in the domain test; it does not claim
that the Rust runtime implements the complete automatic owner updater.

Evidence is preserved under `target/java-parity/point-recovery-phase-validation`:
independent original rounds 2 and 3 each bind 611 immutable inputs, absolute
clock witnesses, and 53,760 unnormalized packet deliveries. Round 1 is retained
as a compilation/setup rejection. The Rust fixture does not compare packet
traces or prove encrypted scheduler parity, JDBC/factory behavior, automatic
runtime admission, or completion of the broader repair goal.
