# Normal-shop expansion: executed original Java

## Source and data

`target/java-parity/expansion-shop-validation` reuses the unchanged original purchase,
inventory, sorting, copying, opening and money writers from the accepted ordinary
extractor. It additionally executes the original `Service.sendThongBaoOK(Player,String)`.
The 56 source/member/field-contract records from 17 original files are independently
hashed before and after execution. Normal player flags are declared false-only field
adapters; exception logging is an explicit throwing adapter. Complete original Player,
Controller, NPC, logging and final-enqueue lifecycles are not certified.

Actual SANTA shop 9 / NPC 39 / tab 19 supplies the 517 offer (50 gems) and 518 offer
(25000000 gold), new flags, empty options and actual templates. Template 1627 is real,
but its SANTA offer is explicitly synthetic. The capacity matrix has synthetic price 5,
four currencies and balances; original opening recalculates 1627's price. Box setup uses
the same explicit new-Item/template assignment adapter as existing bag setup. The initial
throwing createNewItem setup fault is retained before correction and is not a native red.
No original Java or actual JSON input is edited.

## Frozen execution

| Fixture | Rows | SHA-256 |
| --- | ---: | --- |
| expansion_shop_actual_java.tsv | 512 | F7DADE5BAAABAD9B7347822DAE946AF32DA64ABCE828876FDDC1D6164839D7FD |
| expansion_shop_capacity_java.tsv | 13824 | 1A582AF7B766D88FD87AABFE4F8B49A9A422731035A31F41FBF102EB9CCB2C3A |

Both versions 213/214 execute two dependent attempts per setup. Complete encrypted
native packets, all four wallets, bag/box capacity and contents, held offer and shop/NPC
identity are compared on every row. The capacity matrix covers empty, sparse and full
bags, sizes 0/34/35/99/100/149/150/256, box boundaries and a full one-slot box, all four
ordinary currencies and balances through Integer.MAX_VALUE. Registry profiles retain
the shop, delete it, rebind its ID/NPC/price/currency/options, or remove its offers.
Shop ID 39 is an explicitly synthetic replacement, not an actual expansion shop.

The genuine complete native red checks all 14336 rows: actual offers have 512 mismatches
out of 512, and capacity/registry has 13824 out of 13824. Expected bytes are produced by
executed Java, never manually repaired. All rows pass after the native correction.

## Native correction and safety controls

Expansion now checks the held owned view and captured map/NPC/menu again under the
owner session lock. Original signed-byte bag-empty admission precedes the relevant
capacity maximum and payment. Maximum returns the exact notice plus both original
inner and outer money packets. Payment failures retain exact ordinary notices and final
money; ordinary and expansion checkout share the same normal-payment helper.

A successful purchase immediately grows bag or box by one without storing a token,
emits original -26 UTF OK notice, compacts/sends the bag, reopens by the held tag with
all genders, sends the exact success notice and final money. Reopening recalculates
1627's next cached price and updates held shop/menu identity together. Missing tags
preserve Java's completed expansion, missing-shop notice and held view before success
notice and final money. Box contents are not compacted by sending the bag.

Native controls cover wrong map/NPC/menu/shop identity, stale held Arc, deleted live
catalog, retired and rebound owner; a valid deleted-shop control is tied to a Java row.
Separate bag and shop-refresh encoding faults prove no premature debit/capacity/view
commit or OK/bag/shop emission. Imported bag timestamps move with item identity and
box timestamps remain unchanged; new-clock equality is not compared. Encoding-fault
rollback is a native safety control, not original malformed-data parity evidence.

Two distinct final rounds, cert-round-1 and cert-round-2, are accepted against the same
480 discovered Rust/Cargo/TSV/named verifier inputs. Each has 1369 passed, zero failed,
12 existing ignored tests and 35 suites: runtime 435, domain 48, persistence 117 and
world 325 plus one integration test. All 31 gates exit zero.

Each round independently compiles and executes 19 Java families and 56980 reference
cases; the rounds use 38 distinct fresh compilation directories. Eleven original
source/member families, 33 distinct original Java source files and all four raw JSON
inputs remain unchanged. Final proof is retained at
`target/java-parity/expansion-shop-validation/final-proof.json`.
The interrupted initial final-round-1 log is retained and is not counted as an accepted
round. Its missing terminal summary and absence of live validation processes were
checked, and all 480 recorded inputs matched before the fresh recovery rounds.

No live application server/DB, commits, branches, new ignored tests or weakened 50 ms
E2E threshold are used. Existing internal concurrency is unchanged; one outer worker
and test-threads 1 are retained. This certifies the stated normal expansion scope,
not the whole user goal.
The inherited five-package Clippy baseline is 21 diagnostics; a separate broader
workspace audit also observes an unchanged network-test literal warning outside that
baseline. That unrelated file is not modified or falsely reported as a new source defect.
Both accepted rounds retain 21 baseline/current diagnostics with zero new diagnostics
in that preserved scope; the separate domain Clippy gate also exits zero.

## Remaining goal

This does not certify special-shop expansion, nonhuman player flags, negative paid
wallets, other template/hot-reload delivery contracts, duplicate-tag/full-registry order,
all indexed inventory callers, complete NPC/Controller admission, final enqueue/races,
remaining actor/world/reward scopes, live DAO/DB or default-parallel performance.
The broad user goal remains active.
