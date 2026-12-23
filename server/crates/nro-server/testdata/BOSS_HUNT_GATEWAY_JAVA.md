# Original ordinary BHM takeItem gateway and money reply

## Status

The ordinary BHM request route now includes the original outer gateway's final ordinary-money message. Six new native tests and the previous BHM/opened-shop regressions pass in two independent unchanged-tree full validation rounds. Acceptance is recorded in `target/java-parity/boss-hunt-gateway-validation/final-proof.json` with `goal_complete=false`. The full fix-and-Java-parity goal remains active.

## Actual entrypoint evidence and corrected scope

Original `Controller` delegates the buy request to `ShopService.takeItem`. That method calls `buyItemBHM` for `SHOP_DIEMSANBOSS`, then `Service.sendMoney`, including when the helper returns with a missing-offer/full/insufficient notice or silently for a nonpositive price. The original private helper itself does not emit that final packet.

The prior purchase/opened fixtures deliberately executed the helper and omitted `takeItem`. Their native no-wallet-packet assertions proved only that helper comparison, not the full application request. The read-only follow-up identifies this missing layer; the new gateway oracle executes the unchanged original outer method and writer rather than inventing an expected suffix. Historical helper fixtures remain frozen. Current helper-prefix regressions require exactly one final command 6, compare the remaining exact helper bytes and retain wallet/counter/state/reload checks. New full-gateway fixtures independently compare all emitted bytes including that final message.

## Executed originals and explicit adapters

`target/java-parity/boss-hunt-gateway-validation/GENERATE.ps1` inherits the corrected opened-shop/purchase oracle and adds unchanged original `takeItem` and `sendMoney`. Thirteen original Java files supply forty-six records: forty-two inherited records, the two original methods and two field contracts from Lombok-backed `IDMark`. Original mark getters/setters are not claimed separately extracted or compiled; its tag storage is an explicit adapter matching the declared fields. Session version/head storage and nonexecuted hairstyle creation are explicit adapters/traps. All other unmodeled takeItem branches throw.

The parent independent/sequence/capacity fixtures directly set the opened shop. Their wrapper explicitly supplies its BHM tag before the unchanged outer gateway call, modeling the tag ordinarily set by original shop opening. Dynamic opened-shop cases also execute that original opening/cloning/resolution. All active gateway fixtures remain ordinary item 1705; no complete special-shop dispatch or complete Controller maintenance/protection/trade/admission execution is claimed. Original constructors retain their real clock without cross-language timestamp equality claims.

Actual item 1705, shop 29, tab 44, option data and all four item/option/shop/tab JSON source hashes retain their corrected bindings. No original Java, real application server or live database is modified or run.

## Cases

Every profile executes at client versions 213 and 214, covering both original money layouts around the exact 214 boundary.

| Fixture | Rows | Scope |
| --- | ---: | --- |
| `boss_hunt_gateway_purchase_java.tsv` | 1,278 | Original 639 independent ordinary BHM cases at both versions |
| `boss_hunt_gateway_sequence_java.tsv` | 20 | Ten dependent exchanges/insufficient attempts per version |
| `boss_hunt_gateway_opened_java.tsv` | 240 | Held clone/global price/offer/option mutations and success-only refresh |
| `boss_hunt_gateway_capacity_java.tsv` | 720 | Signed-byte free-count ordering, balances/prices/layouts/capacities |
| `boss_hunt_gateway_money_java.tsv` | 288 | Nine signed gold boundaries, four signed gem/ruby values, zero-price unchanged state |

The money matrix includes long MIN/MAX, negative/zero/ordinary gold, int MAX and overflowing old-client gold, four-billion/two-trillion values, and signed int MIN/MAX gems/ruby. Negative imported cash is tested only as raw zero-price serialization: these rows do not prove that negative-wallet paid transactions or persistence admission are valid.

## Genuine failure and fix

`actual-gateway-confirmed-red.log` executes all 2,258 initial native cases over encrypted TCP: four tests fail with 720/240/1,278/20 mismatches respectively. The represented state/purchase/helper packets match, but each complete response lacks original final command 6. This is a real production entrypoint omission, not a change in the original private helper.

The initial Java compilation lacks an explicit trap for unexecuted hairstyle item creation. The following execution exposes a captured Windows CRLF adapter producing 640 extra blank rows. Those fixture/compile defects are corrected without changing original methods or frozen packet output; initial logs/fresh directories remain. The successful original execution freezes the first four fixtures, and a later fresh compile verifies them unchanged while publishing the 288 money rows.

The shared owned purchase preparation revalidates current owner, held view identity and map/shop context under the session lock. It applies the existing ordinary helper and captures ordinary money from that same current player before releasing the lock. The gateway appends exactly that prepared packet on successful, failed and helper-silent admitted attempts. Stale/replaced/retired/rebound requests return no prepared reply and cannot acquire another owner's money. The private-helper test wrapper deliberately returns only the helper portion. The existing `encode_currency` writer is unchanged and also matches the 288 directly compared original writer outputs.

Six native tests execute the four complete encrypted profile groups, 288 encrypted/pure-writer money cases and replaced-view/retirement/same-ID reactivation controls with a valid current-owner original-packet control. Previous real earned-point/Fide/encrypted sequence/native journal/cold reload and ownership tests remain enabled. Focused results are 14 BHM and six opened-shop tests passing; Clippy remains 21 baseline/21 current/zero new diagnostics.

## Acceptance gates

`VERIFY_RUST.ps1` keeps all previous fifteen Java families and adds this 2,546-row family. `VERIFY_FINAL.ps1` accepts two separate unchanged-tree rounds with all six named native tests, all prior opened-shop native tests, no new ignored tests/Clippy diagnostics, exact fixture hashes, before/after/current original source/member/data equality and fresh Java compilation in thirty-two distinct directories. Each round passes 1,355 workspace tests with zero failures, twelve existing ignored tests, thirty-five suites and twenty-eight zero exits. Runtime is 421/Domain 48/Persistence 117/World 325 unit plus one integration. Sixteen Java families execute 20,084 reference cases per round. Four snapshots and the current discovered inventory match 453 Rust/Cargo/TSV/named-reference hashes. Eight original source/member families and all three inherited purchase/opened/gateway actual-data bindings match both rounds/current originals. Clippy remains 21 baseline/21 current/zero new diagnostics. One outer worker, internal concurrency and the original 50 ms E2E threshold remain unchanged.

## Not certified

Complete Controller admission/protection/maintenance/trade gates, generic/special takeItem branches, all final enqueue races, whole-shop removal, non-BHM authoritative compaction/client slots/box/body/login formats, complete Fide confirmation/admission/task/Namek-war, historical wallet reconstruction, original clock equality, complete reward/subclass/RNG behavior, live DAO/database and default-parallel performance remain open. Full generic buyItem admission/notice/delivery/compact-bag/money behavior is the next source-driven priority, not a serializer-only global reorder.
