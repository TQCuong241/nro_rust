# Original opened-shop snapshot and large-capacity parity

## Status

The original cloned shop view, dependent ordinary BHM helper purchases, signed-byte free-bag admission and ordinary cached-cost payment are implemented and accepted in two independent unchanged-tree validation rounds. Acceptance is recorded in `target/java-parity/opened-shop-validation/final-proof.json`; the historical purchase proof alone does not certify this extension. The full fix-and-Java-parity goal remains active.

## Executed originals and adapters

`target/java-parity/opened-shop-validation/GENERATE.ps1` extends the corrected purchase oracle with unchanged `subMoneyByItemShop`. Twelve original Java files supply forty-two member records. Original shop opening, lookup, item resolution, complete Shop/TabShop/ItemShop deep cloning, BHM purchase/inventory/sorting/notice/shop/bag writers and the ordinary payment helper execute. The original signed-byte `getCountEmptyBag` and original bag-capacity writer also execute.

Player, template lookup and transport adapters remain explicit. Coupon storage is an authored field required to compile the original payment helper. The ordinary-money fixture executes that private helper through an explicit wrapper, not the complete generic purchase/delivery pipeline. Unmodeled special-world branches still throw. No original Java files are changed, no application server or live database runs, and original item clocks are not replaced or claimed equal.

Actual item 1705, shop 29, tab 44 and the four item/option/shop/tab JSON source hashes retain the corrected purchase-stage bindings. Rust's NPC 74 remap and newline tab name remain explicit.

## Cases

| Fixture | Rows | Scope |
| --- | ---: | --- |
| `opened_shop_java.tsv` | 120 | Six signed BHM starts, ten global-mutation profiles, two dependent purchases per profile |
| `boss_hunt_capacity_java.tsv` | 360 | Four balances, three prices, ten capacities and empty/one/full layouts |
| `boss_hunt_capacity_bag_java.tsv` | 20 | Original empty/one-item bag packets at all ten capacities |
| `opened_shop_money_java.tsv` | 120 | Gold/gem/ruby, five balances, four initial/current cost pairs, two dependent payments |

The BHM profiles cover increased/decreased/zero prices, removed/newly added offers, changed incremental and ordinary options, duplicate option 76 with last-wins pricing and in-place global option mutation. Tests compare points, bags, held option fields before/after and complete purchase packet bytes. Successful exchanges refresh from the current global shop; insufficient, missing and silent exchanges retain the previously cloned view.

The normal-money tests compare before/after balances, delivery success, retained cost/currency and the same held snapshot across both attempts. Their generic notices and full delivery/wire ordering are not Java-certified by these fixtures.

Capacities are 0, 1, 127, 128, 255, 256, 257, 511, 512 and 513. Original free-slot count narrows to a signed byte. A wrapped zero at 256 or 512 must produce the full-bag notice before price/affordability handling. The existing Rust capacity byte writer already matches all twenty original packets: this stage corrects admission, not that encoder.

## Actual failures and correction

`actual-opened-shop-and-capacity-confirmed-red.log` records three native behavioral failures and one already-passing capacity encoder test. The failures are current-global BHM pricing/refresh instead of the original opened view, wrapped free-count ordering and current-global ordinary cost instead of the cached cost. The normal-payment run records eighty-four mismatch rows.

`OpenedShopSnapshot` owns a deep visible shop clone bound to the session's current player owner and map. Ordinary and delegated opening encode a resolved visible clone before recording it; recording revalidates owner/map/NPC/context. Opening metadata does not dirty the persisted player. Checkout captures the owned view and revalidates owner and Arc identity under the mutation lock. Ordinary payment uses the displayed resolved cost. Successful BHM exchanges prepare bag/notice/current-global refresh before committing, then replace the view; generic refresh-required deliveries publish a newly resolved visible view.

`opened-shop-first-green-attempt.log` records the first four focused green tests. `server-first-regression.log` records 413 Runtime tests plus the existing server integration suites passing before the two additional safety/network tests. The first additional test run contains a fixture-only failure: the authored test character name exceeded the existing ten-character limit. The corrected name does not change gameplay or oracle rows, and both logs are retained.

Six native tests cover the four fixture groups, a second independent 120-row implementation using actual Live Ops overrides and encrypted TCP delivery, and transient metadata/replaced-view/failed-reopen/retirement/same-ID reactivation safeguards. The old purchase, Fide, award and persistence tests remain enabled.

## Acceptance procedure

`VERIFY_RUST.ps1` keeps the previous fourteen Java families and all workspace/documentation/Clippy/skill/bootstrap/generator/source/whitespace gates, and adds this 620-row family. It discovers and hashes current Rust, Cargo, frozen TSV and named validation sources before/after each round. One outer test worker is used; internal concurrency and the original 50 ms E2E threshold stay unchanged.

`VERIFY_FINAL.ps1` accepts two separate unchanged-tree rounds with all six named native tests, no failed/newly ignored tests, unchanged original source/member/data bindings, freshly compiled Java in thirty distinct directories and exact frozen fixture hashes. Both rounds pass 1,349 workspace tests, twelve existing ignored tests, thirty-five suites and twenty-seven gates. Each round executes 17,538 original-Java reference cases across fifteen families. Runtime is 415 tests, Domain 48, Persistence 117 and World 325 unit plus one integration test. All four snapshots and the current 442 discovered Rust/Cargo/TSV/named-reference hashes match. Clippy remains 21 baseline/21 current/zero new diagnostics. Seven original source/member families and the purchase/opened actual-data bindings remain identical.

## Not certified

This stage does not prove complete generic purchase messages/special deliveries, whole-shop removal, all NPC opening/confirmation/admission or final enqueue races, non-BHM bag compaction, full Fide Namek-war/task lifecycle, historical wallet reconstruction, original creation-clock equality, complete reward/subclass/RNG dispatch, live DAO/database behavior or default-parallel performance. Broader ownership, action/reward/pet/event and slow-I/O milestones remain in the active goal ledger.

A read-only controller follow-up identified an outer-layer gap: original `Controller` calls `ShopService.takeItem`, and that outer method calls original `Service.sendMoney` after the BHM helper, even when the helper silently returns or fails. This stage's purchase oracle deliberately executes `buyItemBHM`, not `takeItem`; its original no-wallet-packet assertions certify only the helper comparison. At that historical checkpoint Rust returned the helper sequence directly. The subsequent `BOSS_HUNT_GATEWAY_JAVA.md` stage executes unchanged `takeItem`/`sendMoney`, reproduces 2,258 complete native response failures, fixes owned final-money preparation and accepts two full unchanged-tree rounds including 2,546 new gateway/money cases. The helper fixtures remain frozen and are compared to the explicitly separated helper prefix; independent full-gateway fixtures compare every message. Complete Controller admission/special branches still remain unproven. Normal `buyItem` also sends its own exact Vietnamese notice and compact bag; these ordinary payment-helper rows do not certify that full generic pipeline.
