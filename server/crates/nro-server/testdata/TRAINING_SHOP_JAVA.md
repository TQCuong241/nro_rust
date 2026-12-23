# Original Java training-pack conversion and incremental held options

## Scope and source

The oracle executes unchanged original `ShopService.buyItem`, `takeItem`, normal
payment, item creation, `InventoryService.addItemBag` / `addItemList`, sorting,
bag/notice/money writers, and copied shop views. Original item-service overloads
`createNewItem(short)`, `createNewItem(short,int)` and `getTemplate(int)` are newly
extracted from the ordinary-purchase baseline. The source/member/field-contract
manifest has 57 records from 16 original Java source files.

Numeric `Manager.ITEM_TEMPLATES.get(id)` executes against an explicitly adapted
ID-indexed list of bound actual templates, with the original Manager field
contract recorded. This is not full original Manager/DAO initialization proof.
Inherited ordinary Player/session/Lombok adapters and unsupported special-branch
traps remain explicit. The unused tree-level adapter is not a training-tree
lifecycle proof. The original creation clock runs without a clock adapter, but
creation fields are not compared to Rust. Only nonnegative Java-int-range paid
wallets are exercised. Compilation and execution use a fresh directory with
before/after source and actual-data manifests.

## Actual catalog binding

The four unmodified raw exports under `data/mongodb` are `item_template.json`,
`item_option_template.json`, `shop.json`, and `tab_shop.json`. Actual SANTA shop
9 / NPC 39 / normal type 0 / tab 25 is bound. Original DAO replacement of `<>`
with a newline normalizes the tab name. The isolated setup retains these three
actual offers in original order, not the full NPC catalog:

| Requested template | Actual name | Gems | Option 1 param | Delivered template |
| --- | --- | ---: | ---: | ---: |
| 521 | Tự động luyện tập | 1 | 20 | 521 |
| 1523 | Tự động luyện tập 2 | 9 | 200 | 521 |
| 1524 | Tự động luyện tập 3 | 22 | 500 | 521 |

All three offers are sellable and have `is_new=false`. Their templates have type
27 and gender 3. Delivered 521 is stackable; the two pack templates are not.
Existing filler 869 and relevant option templates are also bound from the actual
exports. Synthetic wallet, option, currency, bag and registry mutations are
declared separately from the real offers.

## Original behavior retained

Direct 521 uses original `createItemFromItemShop` filtering of 249/76/39. For
1523/1524, original purchase instead creates a fresh 521 and re-adds **all** held
offer options, including those flags. Quantity remains one. Delivery uses the
target template while the success notice retains the requested pack name.

Original incremental delivery selects the first incoming option 1/31 and the
first existing matching template. It increases every matching option ID on that
stack with Java signed-int wrap, without increasing stack quantity. If that
existing stack lacks the selected option, the incoming item is still consumed;
no invented replacement option or extra stack is added. Compaction changes the
first matching stack for later purchases in a mixed sequence. All of these
behaviors are compared, including duplicate options and integer boundaries.

Signed-byte empty admission happens before payment even for an incrementable
stack. A full bag and an empty 256-slot wrapped bag therefore fail with original
notices/final money. Ordinary purchase retains its held offer identity and does
not refresh it after global shop deletion, NPC rebinding, retagging or replacement.

## Executed matrices

| Frozen fixture | Rows | Purpose |
| --- | ---: | --- |
| `training_shop_actual_java.tsv` | 1,512 | Three real offers, all genders, balance boundaries, seven bag layouts, two attempts |
| `training_shop_options_java.tsv` | 8,064 | Eight explicit option profiles, four normal currencies, signed/duplicate/missing options |
| `training_shop_cached_java.tsv` | 4,608 | Four mixed four-step orders and four global registry mutations |

Both versions 213 and 214 are covered. Layouts include empty and sparse bags, a
full matching stack, 256 empty slots, a target without option 1, a near-overflow
parameter, and duplicate target stacks/options. Actual balances are 0, cost-1,
cost, twice-cost-1, twice-cost and `Integer.MAX_VALUE`; the one-gem offer naturally
has coincident boundaries. Options profiles use 0/cost/MAX in gold/gem/ruby/coupon;
cached sequences use gem balances 0/31/MAX. Each row compares all four wallets,
capacity, bag content and options, held view, complete encrypted opening packets
and every encrypted purchase packet. Native tests also preserve unrelated point,
tree and box state. No expected bytes are hand-edited.

## Reproduction and correction

The first oracle compilation referenced a nonexistent version-adapter field; it
is preserved and corrected to the inherited `Player.testSessionVersion` before
any fixture was published. The first native build likewise used a wrong NPC type
name; its log is retained and is not counted as parity failure. The complete
pre-fix run checks all 14,184 rows and reports 1,008 / 3,816 / 5,376 mismatches in
actual / cached / options profiles. Existing direct-521 controls remain passing.

The two packs now use the owner-locked ordinary bag route, mapped to 521 with
their unfiltered held options. The shared source-compatible incremental delivery,
empty admission, compaction, notices and final money are retained. All 14,184
executed-original state and full encrypted-wire comparisons pass after correction.

A fourth native control ties valid encrypted output to an original Java row,
preserves imported stack/slot timestamps and stack quantity during increment and
compaction, proves missing-target and unencodable-option rollback before any
wallet/bag/view commit, and rejects an old view after reopening without money.
These malformed-input and stale-view controls are native safety evidence, not
claims about original malformed-data/session behavior or creation-clock equality.

## Acceptance

Two immutable full rounds, `recheck-round-1` and `recheck-round-2`, are accepted in
`target/java-parity/training-shop-validation/final-proof.json`. Each executes
1,377 passing tests, zero failed, 12 existing ignored and 35 suites, with 33
zero-exit gates. Runtime has 443 passing unit tests, Domain 48, Persistence 117,
and World 325 plus one integration test. Four training gateway tests compare all
14,184 original rows and the separate native controls.

Each round independently compiles and executes 21 Java families and 99,484
reference cases. The rounds use 42 distinct fresh compilation directories. All
496 discovered Rust/Cargo/TSV/named-verifier inputs agree across four round
snapshots and the current tree. Thirteen original source/member families, 35
distinct original Java files, eight actual-data binding families and all four
raw JSON exports remain unchanged. The inherited five-package Clippy scope has
21 baseline/current diagnostics, zero new, and a green separate Domain gate.
The existing unrelated network lint and admin HTML whitespace are preserved.

The initial `cert-round-1` is retained and not accepted: Runtime's 443 tests
pass, but `test_deep_pet_damage_ordered_control` fails at authentication with
Windows I/O error 997 after command -74; Cargo stops before all workspace suites
finish. Six unchanged focused runs of that exact test and the existing fragmented
reader control pass. The two subsequent full rounds also execute that exact test
successfully. No Rust/Cargo/TSV input, reader timeout or assertion is changed to
obtain these results. The final verifier explicitly checks and retains both the
failed and successful diagnostic evidence. **The intermittent login I/O root
cause remains unresolved**; passing follow-up runs do not prove it fixed or
justify declaring the whole goal complete.

This is a bounded milestone, not completion of the whole goal. Other special
deliveries, all indexed inventory callers, duplicate-tag/full-registry ordering,
full Controller/NPC/DAO admission, nonhuman flags, original malformed-data and
creation-clock contracts, final enqueue/races, actor/world/reward scopes, live DB,
default-parallel performance, and the observed intermittent E2E login I/O error
remain unproved or unresolved. Internal concurrency and the
50 ms E2E limit are unchanged. No original Java edits, live application server/DB,
commits, branches, new ignored tests or lint allowances are introduced.
