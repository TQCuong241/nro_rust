# Original Java charm-shop gateway reference

Status: accepted on 2026-10-06 after `final-round-1` and `final-round-2`. Each round passes 1391 tests, zero failures, 12 existing ignored tests, 35 suites and 35 zero-exit gates. Runtime has 450 unit tests, Persistence 122, Domain 50 and World 325 plus one integration. This is not completion of the full repair goal.

Each round freshly executes 23 Java families and 137452 original cases. The two rounds use 46 distinct fresh compilation directories and preserve all 512 discovered Rust/Cargo/TSV/named-verifier inputs across four snapshots and the current tree. Fifteen original member families cover 36 distinct Java source files; ten data-binding families and the four raw exports agree. Inherited Clippy stays at 21 baseline/current diagnostics with zero new diagnostics; the separate Domain gate exits successfully without claiming warning-free output. The accepted `final-proof.json` has SHA-256 `9E8AE43EF7E5D8EB40BD611EBE01A9AE88C37F52C2778CAC2B7A95C5253D0ADA`.

## Source and actual data

`target/java-parity/charm-shop-validation/GENERATE.ps1` inherits the ordinary-purchase extractor, not the training-conversion adapter. It replaces only declared unsupported charm-method traps with the unchanged original `ShopService.resolveShopBua` and `ShopService.buyItemBua`, compiles the complete original `player.Charms`, and binds the original `Player.charms` field. Original open/resolve/deep-copy, held-shop lookup, `takeItem`, normal payment, special-item dispatch, bag compaction and packet/money writers remain inherited original members.

The manifest contains 57 records from 18 original Java files. Copying an original class does not establish its complete lifecycle: only the executed paths, known charm IDs and normal shop durations are claimed. The original Java checkout is read-only.

Actual shops 6/7/8 use NPC 21, type 0 and tags `BUA_1H`, `BUA_8H`, `BUA_1M`. Their tabs 15/16/17 retain the DAO newline normalization. Each has the source-order offers `672,671,522,219,218,217,216,215,214,213`, prices `4500,1500,1500,250,100,700,700,250,500,500` gems, new/sell flags true and option `66=0`. All ten actual templates have type 13, gender 3 and stackable metadata. The inherited item/option/shop/tab raw exports and selected records are hashed and independently checked.

## Explicit clock adapter

The oracle provides same-package `services.System` and `player.System` wrappers that delegate only the selected clock calls to `oracle.Clock.now`, with the inherited output contract forwarded. This preserves original method bodies; it is an explicit deterministic adapter, not a claim that Java's real clock or scheduling is equivalent to Rust's.

Rust's test-only clock is an atomic value owned by each `RuntimeHandler`, never a global mutable clock. The real open and purchase gateways read it through the same wrapper used by normal wall-clock requests. Production retains its real clock. Opening and each dependent purchase have an explicit recorded timestamp. Item creation times are not compared with Java.

## Frozen matrices

- `charm_shop_actual_java.tsv`: 10800 steps; SHA-256 `EDB799EFB0A087A2C30C6E9E738ED81CDED2AA680E2718EA77036DADD9B6C94E`.
- `charm_shop_deadlines_java.tsv`: 4800 steps; SHA-256 `E2365B49FEC85CC0DDC8526F21F1F2AEDF81A15C625D1D1FC19FA50C432564D0`.
- `charm_shop_cached_java.tsv`: 3360 steps; SHA-256 `883BF56FBC53B2E06B1DB79402F354C62185F9C110AF93AF7AEFE15959B94B30`.

Total: 18960 steps, client versions 213/214 and two dependent attempts. Every row checks four wallets before/after, all ten signed deadlines, complete held shop identity/tabs/offers/options, bag state, capacity and full opening/purchase packet output through the native encrypted sender and client decoder. Unrelated tree, box, equipment, pet, spaceship and event-counter state is guarded.

Actual profiles cover all genders, zero/below-price/exact-price/two-price/maximum-int balances, expired/active deadlines, zero-capacity empty bags, full one-slot bags and gapped imported bags. Existing charm bag stacks are explicitly synthetic legacy imports: original charm delivery extends deadlines and does not add or increment a bag item.

Deadline profiles include negative/minimum/maximum signed longs, expiry and minute/hour/day boundaries, cast-before-division boundaries around signed-int and 32-bit wrap, and overflow after normal 60/480/43200-minute purchases. No expected state or packet bytes are hand-edited. Domain duration tests and canonical persistence roundtrips reuse all 4800 signed-deadline rows.

Cached profiles mutate the current global registry after opening: removal, retagging, different-ID/NPC replacement, missing requested offer, new ruby/coupon prices and base options, a distinct lower-NPC duplicate tag, or NPC rebinding. The held offer determines initial payment. A successful refresh resolves the current registry by tag and establishes the next held view; missing registry is a charged/extended partial success with original missing-shop notice and final money.

The original DAO orders shops by `npc_id asc`. Rust tag lookup now uses that primary ordering rather than arbitrary hash-table iteration. The duplicate-tag case has different NPC IDs. Same-NPC ties and arbitrary manual insertion order are not established by this adapter or data scope.

## Corrections and native controls

The initial executable matrices retain all 10800/3360/4800 mismatches. Rust now uses source-compatible normal payment notices and final money on failures, no ordinary free-slot admission guard, no purchase-success notice, compacted bag output, and a refreshed original-style duration view. Shop duration parameters use signed-long wrapping subtraction followed by Java's signed-int cast before division.

All ten persisted charm deadlines are signed `i64`, and normal shop-duration extension wraps signed-long addition. Negative deadlines are not activated as unsigned future combat/experience buffs. Canonical documents and legacy JSON/SQL projection preserve the signed range; outside-range numbers and unrelated invalid unsigned timestamps remain rejected. Arbitrary zero/negative/very-large duration arguments to original `addTimeCharms` are not established by the normal-duration gateway scope.

The native control proves that malformed bag-option or refreshed-tab encoding cannot debit, extend, compact or replace the held view. It rejects wrong owners and old views, then ties a valid monthly signed-overflow purchase to an actual Java row, preserves imported item/slot creation identities, writes an isolated local change journal and cold-loads an exact full snapshot with the single expected autosave-version increment. It uses no live database. These are native safety guarantees, not Java malformed-input or final-enqueue equivalence claims.

Retained setup failures are distinguished from parity: initial source-file count, missing test-clock constructors, a remaining old unsigned assertion and an invalid native-control player name. The first post-fix run also retains 240 real duplicate-tag order mismatches. After the primary NPC-order correction, all three matrices and the full native control pass.

## Full acceptance and remaining scope

`VERIFY_RUST.ps1` inherits every Uron milestone gate and adds this Java family. `VERIFY_FINAL.ps1` requires two distinct complete rounds, all before/after/current source hashes, fresh Java compilation directories, unchanged original member/data bindings, complete frozen outputs and retained failures. No Rust, fixtures or named verifier inputs may change during a round.

Complete controller/NPC admission, original real-clock execution, all arbitrary `Charms` arguments, complete DAO/live-DB behavior, same-NPC registry ties, final enqueue races, world/reward/event/RNG and companion/fusion lifecycle remain outside this milestone. The historical authentication I/O error 997 remains an unresolved intermittent root cause; green reruns do not establish its repair. Existing broader-network lint and unrelated admin HTML whitespace are not called clean. No original Java edits, live application/DB, new ignored tests, lint allowances, commits, branches or weakened E2E timing limits are used.
