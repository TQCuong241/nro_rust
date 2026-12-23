# Original Java Uron books and Tennis spaceship flag

## Scope and source

The oracle executes unchanged original `ShopService.buyItem`, `takeItem`, normal
payment, ordinary item creation, `InventoryService.addItemBag` / `addItemList`,
compaction, bag/notice/money writers and copied shop views. It compiles the
complete original `TabShopUron` and executes its gender/visibility filtering.
The source/member/field-contract manifest has 57 records from 19 original Java
files, including the Player Tennis flag and mutable byte-valued tree level.

Extraction inherits the ordinary-purchase baseline, not the training conversion
baseline. This family does not execute the indexed `createNewItem` conversion
overloads or claim an indexed-template-list adapter. Inherited ordinary
Player/session/Lombok adapters and unsupported special-branch traps stay explicit.
The original creation clock executes without an adapted clock, but creation
timestamps are not compared to Rust. Paid wallets are nonnegative Java-int-range
profiles. These are isolated executed members, not a complete original Java
application, Controller, NPC, DAO or registry initialization.

## Actual data

Actual URON shop 4 / NPC 16 / type 0 retains source-order tabs 10 and 13 and the
six selected sellable, non-new offers. Tab 10 contains templates 79-83: type 7,
gender 1, stackable, prices 5/10/15/20/25 gems, option 50 parameters
95/105/115/125/135. Tab 13 contains template 453: type 27, gender 3, stackable
template metadata, price 50 gems, no offer options. Original tab order and DAO
newline normalization are retained. Raw template/option/shop/tab export hashes
and all selected data are recorded in `DATA_BINDINGS.json`.

Only these six offers are retained in the isolated shop. Existing 453 bag stacks
are explicitly synthetic legacy imports. Their presence does not mean original
453 delivery stores a bag item: original `addItemSpecial` grants the Tennis flag
without inserting or incrementing a stack.

## Frozen executed-original fixtures

- `uron_goods_actual_java.tsv`: 12096 steps; SHA-256
  `1E89DF9FF29D99434D6DB7CC2E4DA77D95D1325C08826156CA520E5E049A4467`.
- `uron_goods_cached_java.tsv`: 6912 steps; SHA-256
  `BC29987662E827E8FB38FB4B1AB51F4C5AE241E27DF658EFED79859C0A09D9A3`.
- Total: 19008 steps, client versions 213 and 214, two dependent attempts.

Actual profiles cross six requests, three genders, opening tree levels 1/10,
initial flag 0/1, six wallet boundaries and seven layouts. Layouts cover empty
five-slot bags, sparse imported identities, a full one-slot bag, 256 empty slots
with original signed-byte wrapping, quantity 999, mismatched options and quantity
100 million. Cached profiles use three wallet boundaries, empty/sparse bags and
four synthetic registry mutations 20-23. Tree level switches 1 to 10 or 10 to 1
after opening while the held shop view is retained.

Each TSV row has 31 fields: version, case, profile, shop, tag, gender, request,
initial balance, layout, initial ship flag, mutation, attempt, opening/current
tree levels, opening packets, four before wallets, four after wallets, capacity,
before/after flag, before/after view, before/after bag and purchase packets.
The Rust tests compare every row, full encrypted opening and purchase output,
wallets, bag/options, capacity, flag and retained view identity, while checking
tree, points, box and equipment remain intact. Expected bytes are never edited
by hand to fit Rust.

## Corrections and native safety controls

The complete pre-fix run records 12096/12096 and 6912/6912 mismatches. The ordinary
route previously excluded all templates 77-83 and 453. It now admits books 79-83
through the shared source-compatible bag route. Template 453 instead sets
`has_tennis_spaceship` in the prepared next snapshot and does not add a bag item.
Existing imported stacks, original admission/payment/compaction, notices, final
money and owned held-view behavior remain intact. The remaining 77/78 exclusion
is not asserted to equal the original black-ball predicate, which is 372-378;
synthetic special routing still needs separate executed evidence.

The native control ties a valid 453 purchase to an actual Java row. It verifies
imported quantities, timestamps and slot identity; an oversized bag-option name
forces encoding failure without flag, wallet, bag or held-view commit. A valid
purchase grants the flag, preserves the imported stacks, saves to an isolated
local journal fixture and reloads a cold repository. The complete saved snapshot
and active snapshot equal the purchased state with exactly one autosave version
increment. Reopening replaces the held view and the stale purchase changes
nothing. This is native rollback/persistence proof, not Java creation-clock or
malformed-data/session proof, and no live MongoDB or Java DAO is used.

That control uncovered two real native persistence defects. The compiled
`mongodb_repo.rs` parser inflated explicit capacity 5 to its default 20. After
that was corrected, `PlayerSnapshot.ensure_valid_capacities` still applied
13/20 floors during repository and journal loading. Both floors are removed
for already-explicit valid collections. Missing structured capacities still use
the parser's defaults; populated-slot safety, timestamp-length safety and
duplicate/overflowing-slot repair remain. Separate legacy Java-import defaults
and new-player defaults are unchanged. Direct parser, exact snapshot roundtrip
and normalization regressions include capacities 0/1/2/5/12/13/19/20/99/100/150/256.
Read-only Java DAO array-length context is not executed complete DAO proof.

Rejected capacity and normalization logs are retained. A later native test
failure compared a post-save version 1 to pre-save version 0; only that normal
version change differed, and the test now asserts the complete expected saved
state. Its subsequent Box/snapshot comparison compilation error is retained as
test setup evidence, not a parity result. Focused validation passes 120
Persistence tests, 48 Domain tests and all three Uron tests.

## Acceptance and limitations

`final-round-1` and `final-round-2` each pass 1383 tests, zero failures, 12 existing
ignored tests, 35 suites and 34 zero-exit gates. Runtime has 446 passing tests,
Persistence 120, Domain 48 and World 325 plus one integration. Each round freshly
executes 22 Java families / 118492 cases, with 44 distinct compilation directories
across both rounds. Four before/after snapshots and the current tree agree on all
503 discovered Rust/Cargo/TSV/named-verifier inputs. Fourteen original member
families, 35 distinct original Java files, nine data-binding families and four
raw exports agree. Acceptance is recorded separately in
`target/java-parity/uron-goods-validation/final-proof.json`; it is not full-goal
completion. One outer worker retains internal concurrency and the 50 ms E2E
threshold. Clippy stays 21 baseline/current with zero new diagnostics and a
separate passing Domain gate; unrelated broader-network and global HTML
whitespace findings are not called clean.

The previous training round's authentication I/O error 997 remains unresolved.
Its failed run, six unchanged historical focused reproductions and fragmented
reader control remain preserved. Historical unchanged-input claims refer to the
accepted training inventory, not the currently modified Uron Rust sources.
Green reruns do not establish that the intermittent root cause is fixed.

Complete special deliveries, Controller/NPC admission, original DAO/live DB,
all indexed bag/body/box/login callers, creation-clock equivalence, final enqueue
and races, actor/world/reward/companion/event/RNG lifecycles and default-parallel
performance remain outside this milestone. The full goal is not complete.
