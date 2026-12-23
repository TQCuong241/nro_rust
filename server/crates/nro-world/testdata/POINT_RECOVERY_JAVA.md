# NPoint recovery: executed Java and bounded native coverage

This is a candidate, bounded recovery checkpoint, not completion of the whole Java-port goal. Acceptance belongs to separately hashed validation evidence, not this document.

## Executed originals

- The original 559 Java sources and `LIB_SALE.jar` are compiled unchanged. Real `ItemService`, `NPoint.calPoint`, `Controller`, `Pet.update`, and `PlayerService.hoiPhuc` execute under the existing offline guard.
- `point_recovery_stats_java.tsv`: 160 cases, two actor roles, 80 option profiles. SHA-256: `720070EB6407444255BE0E678EA2C1BC87EF347FC1CC25D11E3FEDCC74D5276A`. Independently repeated in `recovery-stats-java-original-2` and `recovery-stats-java-original-3`.
- Stats round 1 is rejected for runner self-binding. Its original files remain intact. It is not an accepted immutable oracle.
- `fusion_waiting_update_java.tsv`: 216 cases, 12 pet types, three genders, live/recently dead, elapsed 29999/30000/30001 milliseconds. SHA-256: `29C7D54B1FCA2DA397C06DCC5B542456D7CE79C1BDAC03C611ED44B5BFF68268`.
- `point_recovery_update_java.tsv`: 480 cases, 80 equipment-option profiles, live/recently dead, the same elapsed boundaries. SHA-256: `2D1A1DA2F5DAD64B252D0E76BF00D32D037675ADB960930DAE3869842DEAE994`. Independently repeated in `recovery-update-java-original-1` and `recovery-update-java-original-2`.
- The gear-update driver performs two post-equipment pet point calculations: one through the owner and one direct calculation. Native gear-update inputs repeat that exact calculation count; they do not import expected recovery rates or final vitals from Java.
- Real millisecond clock windows are witnessed. Reflection changes input timestamps, not the system clock. Equality-window failures are retried and reported, not normalized into accepted outputs.

## Source behavior preserved

- Flat options 27/28 accumulate with Java int wrapping. Original `resetPoint` does not clear `hpHoiAdd` or `mpHoiAdd`: repeated calculation adds them again, even though removing equipment does not undo earlier accumulation.
- Percentage options 80/81/173 reset on each calculation, accumulate with Java short wrapping, and clamp to 0..100 before computing rates. Option 173 applies separately to HP and MP.
- Recovery rates use final calculated maximum vitals. Reading the cache does not recalculate equipment. Resetting the actor's point calculation state resets accumulated flat options.
- `Util.maxIntValue(double)` in the original default `cn.readInt=true` mode saturates actual recovery amounts to signed int. HP accepts only a positive amount; MP also accepts a negative amount. A dead actor does not recover either vital.
- Recovery is due only when elapsed milliseconds are strictly greater than 30000. A due dead tick advances the clock without resurrection. One update does not catch up multiple missed periods.
- Visible waiting mode0/status4 pets recover without changing status or presence. The HP update is command -30, subcommand 14, negative pet id, current HP, effect byte 0, maximum HP; owner and same-zone peer receive it. There is no private pet MP packet.

## Native scope and admission

`SetPetPointRecoveryRates` explicitly binds calculated NPoint rates to the current world actor, owner session, and identity. Binding preserves an existing actor's recovery clock. Combat-only actors with no NPoint binding do not gain invented recovery behavior. A new binding starts at the original default clock value zero.

The 216-case matrix exercises actual domain calculation, world registration, waiting transition, optional death sync, and `World.advance_time`. The 480-case matrix adds actual equipped domain calculation, all option boundary profiles, actor/recipient checks, and recovery-clock assertions. A separate 480-case service test runs the actual world commands and tick through the targeted packet encoder, comparing all owner/peer bytes: 160 recovery packet deliveries.

Additional native-only safety tests exercise wrong identity/session, stale sequence rejection, signed field consistency, repeated bindings, death/revival, home maps, hidden recovery and same-actor fusion/restore. These safety tests are not advertised as executed Java lifecycle matrices.

## Still required

- Automatic runtime NPoint updater admission is deliberately not enabled by this checkpoint. Runtime receives/authorizes the new event type, but its scheduler does not issue `SetPetPointRecoveryRates` yet. Existing Controller-only oracles do not run Java's global updater, so silently enabling it would introduce unmodeled first-tick recovery and unsolicited packets.
- A source-backed outer owner-update scheduler oracle and public encrypted recovery lifecycle test are needed before enabling runtime admission. Do not suppress additional packets, rebase the default zero clock to login time, weaken assertions, or change E2E observation windows to make those tests pass.
- Owner passive recovery, charging, stamina recovery, gear removal/recalculation phase matrices, effect-driven rates, high-vital overflow, factory/JDBC/storage, death timers and broader home/hidden scheduling remain unproved.
- Preserve the prior whole-workspace proof as historical. Current acceptance needs a fresh whole-workspace run, unchanged ignored-test inventory and an independent evidence rehash. The whole goal stays active.
