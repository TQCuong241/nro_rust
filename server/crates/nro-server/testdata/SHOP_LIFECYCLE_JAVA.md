# Opened-shop lifecycle: executed original Java

## Evidence and scope

The original Java purchase gateway buys from the player's copied opened shop, not a
fresh lookup of the live global shop ID/NPC. Ordinary purchase never automatically
reopens that view. BHM success does reopen by the held tag, so a replacement may have
a different NPC or shop ID. If the tag is absent, original opening catches the missing
shop exception, sends its exact notice, and retains the held view after the completed
purchase. That original partial-success response is not a stale-owner rejection or a
bag-encoding preparation failure.

`target/java-parity/ordinary-shop-lifecycle-validation` reuses the accepted ordinary
source extractor without editing original Java. The 53 source/member/adapter records
from 16 original files are independently hashed before/after execution. Original
`buyItem`, `buyItemBHM`, `takeItem`, `opendShop`, `getShop`, shop-copy constructors,
inventory delivery/sort and all relevant packet writers execute.

Actual data binds BUNMA shop 1 / NPC 7 / tab 1 and BHM shop 29 / NPC 21 / tab 44,
real new flags and item templates 220, 457, 869, 1705. Offer prices/options, bag/wallet
profiles and global-store lifecycle mutations are explicit synthetic setup. Shop ID 39
is an explicitly authored replacement of the actual BHM shop, not invented template
data. Registry storage/session setup remain adapters; full global-store, Controller,
NPC admission and final-enqueue lifecycles are not proved.

## Frozen outputs

| Fixture | Rows | SHA-256 |
| --- | ---: | --- |
| ordinary_shop_lifecycle_java.tsv | 5120 | 96AF1E8480C3070A313B3069874BDB791D2FD0576C9F43DFC7A1370C226AAE00 |
| boss_hunt_shop_lifecycle_java.tsv | 2400 | DF37FD2FC6EF15120466F310993ED0EA640B2017548CD5294A1A3237B5292BD0 |

All rows run original Java for clients 213/214 and compare complete encrypted native
opening/purchase responses, authoritative bag state, wallets/points, held prices/options
and BHM refreshed shop/NPC identity. Each setup has two dependent purchase attempts.

Ordinary profiles cover four actual items, all four supported payment currencies,
five nonnegative balances, sparse/full/empty/256-slot layouts and four mutations:
delete the global shop, rebind its NPC/tag, replace tag/type/price/currency/options, or
replace it with empty tabs. BHM profiles cover six signed-counter-compatible initial
balances, five prices, the same four capacity/layout forms and five mutations:
delete the global shop, rebind NPC, remove the held tag, clear offers, or replace the
shop under a new ID. Prices and paid wallets are nonnegative; valid negative-money
transactions and new creation-clock equality remain unproved.

The first complete native runs check every row: ordinary has 2560 mismatches out of
5120; BHM has 1528 out of 2400. Already-matching profiles are kept, not cherry-picked
away. The initial absent-shop-39 setup fault is retained separately; the subsequent
complete BHM run supplies the actual red evidence. Expected packet bytes are never
fabricated or edited by hand.

## Correction and controls

Checkout authorization derives shop identity from the owned held snapshot and captured
map/NPC/menu context, rechecked under the owner session lock, independently of live
catalog existence. Missing/wrong menu context, NPC/map/shop ID, stale Arc and retired
owner still cannot mutate inventory or emit shop/bag/money data. The existing sell
lookup is not silently migrated by this purchase change.

BHM refresh finds the live shop by the original held tag and applies overrides for its
actual current ID. It prepares bag/notice/refresh output before commit; a missing tag
commits the original completed exchange plus exact missing-shop notice, retains the
held view, and appends final money. Successful refresh updates both held snapshot and
native menu identity together under the same owner lock, allowing the next purchase
after a supported ID/NPC rebind. Prepared bag/refresh encoding errors remain native
fail-closed controls, not certified Java malformed-data behavior.

Two matrix regressions cover all 7520 steps. Native safety controls also cover a deleted
catalog with invalid menu/retired owner and a new-ID override competing with an old-ID
override. Valid control packet sequences are independently tied to executed Java rows;
old views cannot be reused after refresh. Source creation-clock values are not compared.

Two distinct final rounds are accepted against the same 472 discovered Rust, Cargo,
TSV and named verifier inputs: each has 1365 passed, zero failed, 12 existing ignored
tests and 35 suites. Runtime has 431 passing tests; domain 48, persistence 117 and world
325 plus one integration test remain green. All 30 gates exit zero. Clippy retains its
21 baseline diagnostics with zero new diagnostics.

Each round independently compiles and executes 18 Java reference families and 42644
cases; the rounds use 36 distinct fresh compilation directories. Ten original
source/member families, 33 distinct original source files and all four raw JSON inputs
remain unchanged. Final proof is retained at
`target/java-parity/ordinary-shop-lifecycle-validation/final-proof.json`.
The original 50 ms E2E requirement, existing internal concurrency, one outer worker and
test-threads 1 stay unchanged. No live application server/DB or original Java edits are
involved. This is acceptance of the stated lifecycle scope, not whole-goal completion.

## Remaining goal

This does not certify duplicate-tag registry ordering, all generic/special delivery,
whole NPC/Controller admission, sell/body/box/login contracts, all indexed bag callers,
all actor rewards/targets/buffs/companions, final enqueue races or live DB/DAO. The full
user goal remains active; green bounded parity is not whole-server completion.
