# Original Java magic-bean purchase and held Uron visibility

## Scope

The oracle executes unchanged original `ShopService.buyItem`, `takeItem`,
`buyMagicPean`, inventory delivery/compaction, bag and money writers, and item
creation/template members. It also compiles the complete original
`shop/TabShopUron.java` and binds the original `MagicTree.PEA_PARAM` field.
The source/member/field-contract manifest contains 64 records from 19 original
source files. Extraction, compilation and fixture comparison happen in a fresh
directory with before/after source and actual-data manifests.

The new item-service members are `createNewItem(short)`,
`createNewItem(short,int)` and `getTemplate(int)`. The last member executes its
original numeric `Manager.ITEM_TEMPLATES.get(id)` lookup against an explicitly
adapted ID-indexed list of bound templates. This does not prove the full item DAO
or original Manager initialization. The mutable tree-level adapter retains the
original byte field contract. Normal player flags are false; all paid wallets
are nonnegative. The original creation clock runs, but creation times are not
compared to Rust.

## Actual bindings

Four raw exports are bound without modification: `item_template.json`,
`item_option_template.json`, `shop.json`, and `tab_shop.json` under
`data/mongodb`. The isolated oracle retains only bean offers; tab names use the
original DAO replacement of `<>` with a newline.

| Shop | NPC | Tab | Actual bean pack offers |
| --- | --- | --- | --- |
| BUNMA / 1 | 7 | 3 | 298 |
| DENDE / 2 | 8 | 6 | 298 |
| APPULE / 3 | 9 | 9 | 297 |
| URON / 4 | 16 | 13 | 297,298,299,596,597,296,295,294,293 (original order) |

These offers cost 10 gems, are sellable, and have `is_new=false`. Pack IDs
`293,294,295,296,297,298,299,596,597` map respectively to delivered templates
`13,60,61,62,63,64,65,352,523`.
Original purchase delivers 30 beans, discards the pack offer's options, and uses
the current tree level: option 48 at levels 1/2, option 2 at levels 3 through 10,
with original parameters `100,500,2,4,8,16,32,64,128,256`.

Original Uron filters the view at opening. A later purchase uses the held offer
without filtering it again against a changed current tree level. Ordinary bean
purchase does not refresh that held view. Actual template 598 is the gender-0,
type-5 Avatar, not a synthetic tenth bean. Original Uron's level-10 list mentions
598, but its actual tab has no such offer; opening at level 10 has no bean offer.

## Executed matrices

| Frozen fixture | Rows | Purpose |
| --- | ---: | --- |
| `bean_shop_actual_java.tsv` | 11,520 | Four actual contexts, levels, wallets and bag layouts |
| `bean_shop_cached_java.tsv` | 9,600 | All opening/current level pairs with two dependent purchases |
| `bean_shop_visibility_java.tsv` | 7,200 | Uron levels and requested IDs, including absent 598 |

Both client versions 213 and 214, all three genders, two dependent attempts,
wallets below/at/above the price, and four native bag profiles are covered.
The profiles include sparse slots with a bean stack at 980, a full matching
stack at 900, and the 256-empty-slot signed-byte wrap. The actual fixture's
wallets are 0, 9, 10, 19, 20 and `Integer.MAX_VALUE`; cached profiles use 40,
and visibility profiles use 0, 10 and 40. Bags, wallets, tree levels, held views,
encrypted opening packets, and every encrypted purchase packet are compared.
No expected bytes are hand-edited.

## Correction and native controls

The complete pre-fix run executes all 28,320 steps and reports respectively
11,232 / 9,360 / 6,480 mismatches. An earlier cached-profile setup failure is
preserved separately; only its overlength account name was corrected before
the complete red run. It is not counted as a Java parity failure.

Bean packs now use the owner-locked ordinary bag purchase route instead of the
legacy generic delivery route. This retains signed-byte empty admission before
payment, held-offer identity, compact source bag output, exact success/failure
notices and final money. It uses the delivered template for stacking and the
pack name for the success notice. All 28,320 original Java steps pass after
the correction.

A fourth native test preserves imported stack/slot timestamps across merging
and compaction, compares its successful encrypted output to an executed Java
row, and verifies no wallet/bag/view mutation for missing delivered templates,
invalid tree levels 0/11, or an unencodable option name. These malformed-input
rollbacks are explicit Rust safety controls, not claimed original Java behavior.
New creation time is checked only for positivity and slot identity, not clock
equivalence. The inherited ordinary owner/held-view guards remain required.

## Acceptance

Two immutable full rounds, `cert-round-1` and `cert-round-2`, are accepted in
`target/java-parity/bean-shop-validation/final-proof.json`. Each executes 1,373
passing tests, zero failed, 12 existing ignored and 35 suites, with 32 zero-exit
gates. Runtime has 439 passing unit tests, Domain 48, Persistence 117, and World
325 plus one integration test. The four new bean tests include all 28,320 Java
steps and the separate native safety controls.

Each round independently compiles and executes 20 Java families and 85,300
reference cases. The two rounds use 40 distinct fresh compilation directories.
All 488 discovered Rust/Cargo/TSV/named-verifier inputs agree across four round
snapshots and the current tree. Twelve original source/member families, 35
distinct original Java source files, seven actual-data binding families and all
four raw JSON exports remain unchanged. The inherited five-package Clippy scope
retains 21 baseline/current diagnostics, zero new, and a green separate Domain
gate. The already recorded unrelated network lint and admin HTML whitespace are
not altered or misreported as clean.

This is a bounded milestone, not completion of the whole goal. Full
Controller/NPC/catalog initialization, nonhuman flags, original malformed-data
behavior, final enqueue/races, other special deliveries, all indexed inventory
callers, live DAO/DB, original creation-clock equality, and default-parallel
performance remain unproved. The 50 ms E2E limit and internal concurrency are
unchanged; no new ignored tests or lint allowances are introduced.
