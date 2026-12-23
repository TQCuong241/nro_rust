# Original boss-hunt purchase: bounded Java parity

## Status

The dedicated `SHOP_DIEMSANBOSS` ordinary Xu Chill purchase route is implemented and accepted in two unchanged-tree full validation rounds. Focused and full tests pass for the actual Runtime handler, compact bag encoder, encrypted purchase sequence, native journal reload and ownership guards. The full fix-and-Java-parity goal remains active.

## Executed originals and explicit adapters

`target/java-parity/boss-hunt-purchase-validation/GENERATE.ps1` extracts unchanged members from twelve original Java files, with forty-one source-member records. It executes original `buyItemBHM`, shop opening/resolution/normal-shop serialization, inventory creation/addition/incremental options/ordered option equality/stacking/sorting/bag serialization, item option removal/copy/getters, complete shop classes, complete `PlayerEvent`, original notice serialization and relevant original special-item predicates.

Player, template lookup and message transport adapters are authored and explicit. Unmodeled black-ball/Namek-world, charm, egg, HP/MP, spaceship, Uron and other-shop branches throw rather than manufacture successful output. The complete Java application, full constructors and special-world deliveries are not certified. Original item constructors use their real Java clock; creation timestamps are not compared between languages.

## Actual data binding

The actual imported item is Xu Chill 1705, type 27, gender 3, power requirement 0 and stackable. The actual raw shop is 29/NPC 21/type 0, tab 44 with `Điểm<>Săn Boss`, normal cost 0 and option 76 price 5; `is_new` and `is_sell` are true. Rust maps this shop to Fide/NPC 74 and resolves the tab separator to a newline. NPC and tab identifiers are not fields in the normal shop packet.

The initial authored adapter used tab 54/NPC 74 and left the Java `isNew` default false. The initial isolated test also lost the actual offer after a missing-offer row. These are fixture/data-binding errors, not production gameplay reds. Both are corrected using the actual JSON data. A one-time, expected-hash-guarded rebind preserves historical fixtures in the fresh Java output directory and updates frozen rows only through executed original Java output. All final rounds must use the corrected bindings.

Four actual JSON files and selected item/option/shop/tab records are frozen in `DATA_BINDINGS.json` and checked before/after Java execution, across both rounds and against current data.

## Cases and failures

- `boss_hunt_purchase_java.tsv`: 639 independent cases across nine signed BHM boundaries, seven prices, empty/full/sparse bags, stack limits, missing offers, duplicate option 76, option removal and incremental options.
- `boss_hunt_purchase_sequence_java.tsv`: ten dependent purchases starting at 40 BHM, eight successful exchanges and two insufficient-point notices.
- `boss_hunt_bag_java.tsv`: fifteen original post-sort packet profiles, including empty bags, imported optionless items, sparse ordering and signed/threshold option 213 values.

The private-helper compile failure and the original Java import setup failure are retained but are not behavioral failures. The subsequent actual Runtime/old indexed-bag tests reproduce two real failures, retained in `actual-purchase-and-bag-confirmed-red.log`. Executed purchase cases also expose twenty-one shop refresh failures from rejected Java-short narrowing; imported signed option 213 exposes clamping instead of Java narrowing. Those production defects are corrected without narrowing the fixture coverage or changing original Java.

## Dedicated purchase behavior

The handler captures the current session allocation, revalidates that owner and opened shop, rejects a missing offer before the bag-full check, requires a free bag slot even for a mergeable stack, uses the last option 76, stays silent for nonpositive prices and uses signed Java subtraction for deficits.

An affordable positive exchange spends only BHM. The ordinary Xu Chill delivery removes options 249/76/39, supplies option 73 only for newly created optionless items, implements first incremental option 1/31 with wrapping addition, preserves ordered option equality and the original 100000000 stack guard/fallback. It repeatedly swaps the first empty slot with the last occupied slot, preserving item and slot timestamps. It emits bag, exact Vietnamese notice and refreshed all-gender shop, without a currency packet.

The admitted route supports only the actual ordinary Xu Chill template. Unsupported special-world deliveries and hidden/unencodable offers do not debit. Candidate state and packets are prepared before committing a purchase. This does not prove atomicity against every asynchronous world-retirement or final reply-enqueue race.

## Bag encoder scope

Original `sendItemBag` sorts authoritative inventory and writes capacity followed only by occupied records; it does not write empty-slot sentinels. Original login/body/box packets have different slot contracts. `encode_compacted_item_bag_update` therefore requires already compacted slots, preserves actual options without synthesizing option 30 and is used by this dedicated purchase route.

The existing indexed encoder remains in other callers until their authoritative inventory mutations and client slot selections are migrated together. This is not certification or a global change of every bag update, login, equipment or box path. Shared item/shop option parameters now use Java short narrowing rather than rejection/clamping, with existing packet tests retained.

## Native integration

Six Runtime tests execute all independent cases and post-purchase packets, the fifteen imported bag profiles and a real World boss award from 39 to 40 BHM followed by Fide selection 3 and all ten original dependent purchases. Native encrypted loopback delivery matches each original packet, leaves ordinary balances and neighboring counters unchanged and rejects cloned reward replay. Journal save and a separate cold repository reload preserve the final eight Xu Chill, BHM and timestamps.

Additional native controls reject unopened/wrong-map shops, retired and same-ID-reused allocations, unsupported/hidden offers and failed shop encoding without a debit. They are safety regressions, not claims that the authored ownership model is the complete Java lifecycle.

## Full validation acceptance

Two independent rounds accept 1343 passed, zero failed, twelve existing ignored tests and thirty-five suites each. Each round passes twenty-six gates: Domain 48, Persistence 117, Runtime 409, World 325 unit plus one integration result. Clippy remains 21 baseline/21 current/zero new diagnostics. Fourteen freshly compiled Java families execute 16918 cases per round in twenty-eight distinct compiled directories. Four source snapshots and current inventory match 430 Rust/Cargo/TSV/named-script hashes; six original Java source/member families and purchase data bindings match before/after/both rounds/current originals.

`target/java-parity/boss-hunt-purchase-validation/final-proof.json` has `accepted=true` and `goal_complete=false`. Only documentation and the progress journal change after acceptance, followed by another current-source/original/data verification. The single outer worker/thread, internal concurrency, original 50 ms E2E requirement, existing ignored tests and prior diagnostics are retained. No real application server/live database, original Java edits, commits, branches, subagents or whole-repository formatting are used.

The admitted independent purchase fixtures have capacities 0/1/20. Larger capacity byte-count wrapping and preserving opened-shop clones across live admin price/offer changes are explicit next-stage work; the current stage does not certify those cases. Broader composite confirmation/menu/purchase/lifecycle flags remain false even though the narrowly listed ordinary purchase cases are proven.

Remaining work includes other bag callers and slot compaction, Fide eligibility/admission/task/Namek-war lifecycle, generic final reply enqueue and races, other rewards/drops/ranks/tasks/pet attribution and subclasses, detached settlement, target/boss episode/stat/buff/selection/deadlines/scope, NPC/map/companions/egg/hold/fusion/HTVV, event/admin/RNG, slow-I/O admission/persistence/live DB/DAO and default-parallel performance/F01/F05/F07/F11. Historic unrelated wallet balances are not reinterpreted as BHM.

## Outer gateway follow-up

This historical oracle executes private `buyItemBHM`, not public `takeItem`. Its no-ordinary-money packet comparison is a bounded helper claim. The later `BOSS_HUNT_GATEWAY_JAVA.md` stage executes unchanged original `takeItem` and `sendMoney` and verifies that admitted ordinary BHM requests append exactly one final ordinary-money message, including missing/full/insufficient/nonpositive helper outcomes. Rust now captures that message under the same owned purchase lock. The frozen helper packets remain unchanged and are checked as an explicitly separated prefix, while independent full-gateway fixtures check all bytes/order at versions 213/214. Original private-helper status and historical acceptance counts do not imply complete Controller admission, special deliveries or generic final enqueue certification. The full goal remains active.
