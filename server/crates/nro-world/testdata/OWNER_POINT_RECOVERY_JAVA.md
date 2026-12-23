# Original owner updater and recovery scheduling evidence

The historical foundation checkpoint is `point-recovery-full-source-3`: 1450 passed, zero failed, the existing 12 ignored tests, 35 suites and 84 gates. Its independently rehashed proof is `point-recovery-final-proof.json`, SHA-256 `07EBB58AA07C0343B29107E2FF19A95B38D3485B8838640A9D571CC60A47D32F`. Later source changes require a fresh whole-workspace checkpoint.

## Executed original Java

`owner-update-java-original-2` and `owner-update-java-original-3` independently compile all 559 original Java sources with JDK17. Each binds 584 immutable inputs, including the original library, actual item/map/caption/task exports, both JDK executables, driver, runner, historical rejected round and parent proof. The originals are not modified; the offline guard reports no forbidden network, write or process operations.

The direct owner updater fixture contains 150 cases: owner in map0, each home map21..23, or no zone; pet waiting visibly, hidden/fused, or in each home map; live/recently dead; elapsed29999/30000/30001ms. `owner_point_recovery_update_java.tsv` has SHA-256 `F0CB74026F88662F0417A013E18F628F7AF8C4F48BA8E2C487BBA4C6189D3D31`. All original owner/peer packet bytes are retained. Neither equipment stats nor vitals are imported from expected outputs.

For the direct boundary matrix, an NPoint subclass records the actual point-update window, sets only that update's elapsed timestamp input, and calls original `super.update`. It does not replace the clock or the owner updater. Equality requires the exact same real millisecond before and after each invoked original NPoint update. There are 30 owner and 12 pet point-update calls. Home/no-zone gates skip calls; their clocks remain unchanged. Absolute clocks and outer durations are retained separately. A zero-width window for the entire owner updater is not claimed.

Round1 is rejected for the measurement setup: it demanded a zero-width window for the entire owner updater, including unrelated task-routing work. It produced no accepted matrix row. Its unchanged logs, input manifests and result remain stored; this is not a native behavioral red. Equality assertions are not relaxed in the repaired component-local witness.

The separate scheduler cohort calls actual `Player.start` in 11 states: visible, recently dead pet, hidden/fused pet, each home map, disposed, bot, disconnected, null session and null name. Original `Player.run` and original session `isConnected` are not overridden. A recording owner-update wrapper calls `super.update` and stops through the source name gate after three calls. All source-created updater threads are joined and confirmed terminated. Eight active scheduler cases produce 24 updates; three connection/name-gated cases produce none.

Real waits confirm the source initial500ms sleep and subsequent1000ms period, not a500ms period. Raw epoch and monotonic timestamps, update durations, intervals, clocks and packets are retained without normalization. The one-millisecond lower-bound allowance for subsequent intervals accounts for source wall-clock quantization; it is not an E2E observation-window change. Overrun scheduling is not proved by this cohort.

The first source updater observes default recovery clock0. Live visible/hidden pets recover; a recently dead pet only advances its clock. Home/disposed/bot owner updates do not run point recovery. Original owner updates can also emit owner point-recalculation and task packets. They are retained, not suppressed or claimed as native owner-packet parity.

## Native scope

The native test compares all150 cases at the point-recovery component boundary. It calculates its own pet stats, registers/binds an actor, exercises actual fusion/death commands, sets the elapsed clock input and calls actual `update_pet_point_recovery`. Cross-zone/home/no-zone input state is arranged directly to isolate the updater gate. It compares pet maximum/current vitals, rates, recovery-clock change, status and map. One visible public update and one hidden private observation are expected. It does not compare owner vitals or packet sequences and is not an encrypted scheduler lifecycle test.

The first two combined native rounds are rejected because they ran unrelated full-world orphan cleanup on these deliberately arranged no-owner/cross-zone inputs. That pipeline does not represent Java's still-connected owner object and retained disciple pointer. Their logs, snapshots and separate identity assertions are preserved. The repaired matrix explicitly tests the recovery component only; it does not claim full `World.advance_time` retention of those transient states. No fabricated fallback actor is substituted and all150 vital/clock assertions remain intact. Existing216/480-case foundation matrices still exercise full world commands/ticks.

The separate fresh-identity regression runs actual replacement/waiting/binding commands and full `World.advance_time`. It requires a same-identity actor clone to preserve its binding/clock, while a changed identity drops both. The waiting command isolates point recovery from ordinary follow movement; the no-update assertion before binding remains exact. A new explicit rate binding then starts at source default clock0 and recovers on its first eligible update. This is a native lifecycle guard backed by original constructor/default-clock observations, not an executed Java replacement/factory matrix.

`fresh-identity-native-red-3` is the complete immutable behavioral red: all150 component cases pass and the identity assertion fails with inherited clock30001. The first post-fix green attempt observes the corrected unbound clock but is rejected for a follow-mode fixture assumption: ordinary movement emitted an unrelated update. Its output is preserved; the fixture now explicitly requests waiting mode before observing recovery.

## Admission remains deferred

Automatic runtime binding remains disabled. Production owner cadence, its complete recalculation lifecycle, encrypted owner/pet recovery publication, overrun behavior, gear removal/phases, owner stamina/charging, high-vital overflow, fresh factory/JDBC/storage, and broader effects must still be proved. Do not rebase default0 to login time, suppress additional frames, alter E2E50ms windows/concurrency, or change the ignored-test inventory. This checkpoint does not complete the whole goal.
