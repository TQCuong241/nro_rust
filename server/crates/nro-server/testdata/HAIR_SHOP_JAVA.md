# Original Java hair-shop gateway reference

Status: accepted on 2026-10-06 after `final-round-3` and `final-round-4`. Each round passes 1396 tests, zero failures, 12 existing ignored tests, 35 suites and 36 zero-exit gates. Runtime has 455 unit tests, Persistence 122, Domain 50 and World 325 plus one integration. This milestone does not complete the full repair goal.

Each accepted round freshly executes 24 Java families and 158476 original cases, including all 21024 hair steps. The two rounds use 48 distinct fresh compilation directories and preserve all 524 Rust/Cargo/TSV/named-verifier inputs across four snapshots and the current tree. Sixteen original member families cover 40 distinct source files; eleven data-binding families agree. Inherited Clippy stays at 21 baseline/current diagnostics, zero new; the separate Domain gate exits successfully without a warning-free claim. Accepted `final-proof.json` SHA-256: `9BD0ED0DF3AC67764AC6DF862A5930BA88CDC34A75EBD5A98197B4BCE5FE004D`.

## Original source and actual data

`target/java-parity/hair-shop-validation/GENERATE.ps1` inherits the ordinary-purchase oracle, not training conversion. It replaces explicitly declared hairstyle traps with unchanged original item creation, indexed template lookup, `Service.Send_Caitrang`, `Service.RadarSetAura`, both `sendMessAllPlayerInMap` overloads and `MapService.isMapOffline`. Original open/resolve/deep-copy, `takeItem`, money and inventory writers remain inherited. Original `Player.getHead/getBody/getLeg/getAura/auraPower/isPl`, source outfit arrays, complete `ConstPlayer` and `ConstMap`, and `Zone.getPlayers` are extracted without rewriting their bodies.

The manifest has 86 records from 22 original files. Some compiled helpers/arrays are explicitly not executed; copying a complete class is not a proof of its entire lifecycle. Original Java remains read-only. The reference inventory hashes all 559 Java files, five raw exports and 34 member/data binding files; that count is an integrity check, not an executed-coverage claim.

Actual shop 5 uses NPC 39, tag `SANTA_HEAD`, type 0 and tab 14, with the DAO-normalized name `Tiệm\nHớt tóc`. The nine source-order templates 412 through 420 are free gold offers, not new, sellable and have no shop options. Heads are `64,30,31,9,29,32,6,27,28`; their genders are respectively three Earth, three Namek and three Saiyan. Actual map 0 has type 0; actual map 21 has offline type 1. Raw item, option, shop, tab and map exports are bound by SHA-256.

## Source behavior

The original `takeItem` hairstyle branch creates the requested known template and assigns its signed-short head. It does not consult the held offer, reject a different gender/type/negative head, debit money, inspect free bag slots, insert a bag item, compact inventory or refresh the shop view. The matrix deliberately includes known non-offer templates 0, 869, 1087 and 1762 as well as all nine offers across all genders. This is an executed source contract, not permission to accept missing templates or weaken native owner/map/view admission.

`Send_Caitrang` calls `RadarSetAura` before sending appearance: buyer output is `127,-90,-25,6`, with the original Vietnamese success notice. Aura broadcasts using the Zone overload even on an offline map. Appearance uses the Player overload, which sends only to the ordinary buyer offline. Therefore the ordinary same-zone peer receives `127,-90` online but only `127` offline. This distinction is preserved rather than treating all appearance broadcasts as public.

Native appearance also now follows executed ordinary fusion 4/6/8 parts. Different player/pet costumes 1553 and 1693 produce `1578,1581,1582` for fusion 6/8; equal costumes do not. Fusion 8 otherwise uses the original gender rows `870,871,872`, `873,874,875` and `867,868,869`. All 59 actual costume IDs from the original aura switch and 17 power profiles cover exact threshold boundaries, neighboring values and maximum signed-long power.

## Frozen matrices

- `hair_shop_actual_java.tsv`: 1944 steps; SHA-256 `B402A464FC5223532F80D15DDF1E19179B1F9A138D0BD84E812A82F9EC7664A5`.
- `hair_shop_cached_java.tsv`: 2184 steps; SHA-256 `6DE9DAB4E4F4922121892EBEDEA0985512B6C824F2B97A676D5DB5EA4C759427`.
- `hair_shop_appearance_java.tsv`: 8736 steps; SHA-256 `B10BA564C86377AAB05394CE6D8D7A2177B41EAF18F74996B775A84872947E9A`.
- `hair_shop_aura_java.tsv`: 8160 steps; SHA-256 `0EFFF2E9E0A91A64718DE095E7DF3659D9AE8D41747BBB1510B9F2E0CDCC78B2`.

Total: 21024 executed steps, client versions 213/214 and two dependent attempts. Each of 37-column rows compares four wallets, persisted head, visible head/body/leg/aura, whole held shop identity/tabs/offers/options, complete bag/capacity, player/pet equipment and full opening/buyer/peer packets. Buyer and peer outputs go through the native encrypted sender and decoder. A unique peer marker queued after each request is a reliable barrier: readers collect all earlier packets without assuming a correct packet count or weakening timeouts. Full native snapshots must differ only in head.

Actual profiles include zero/ordinary/maximum wallets, zero-capacity, full and gapped imported bags. Cached profiles cover deleted, retagged, replaced and missing-offer registries, plus explicit held offer costs/currencies/options or offer removal. Those are synthetic state mutations after a real opening, not complete original registry/controller lifecycle proof. Costume and fusion state are explicit adapters; indexed body slots contain actual null `Item` objects in Java.

## Native safety and retained failures

The dedicated handler retains owner, map, pointer-identical held view and pending-menu admission. It prepares validation, aura, appearance, notice and money before committing the head; money/view/bag/gear/companions remain unchanged. Native controls reject wrong owners, equal-content stale views, a mismatched pending map, missing templates and invalid snapshots without mutation. A successful non-offer negative-head request is saved to an isolated local change journal and compared after cold reload as a complete snapshot with one expected version increment. No live application or database is used.

Setup artifacts retain the initial missing Java `Item` import, missing option-66 binding and Rust test cost-type compilation failure. After setup was valid, all 1944/2184/8736/8160 rows genuinely failed before production changes. The complete red log and input hashes remain available. The first fixed run passes all 21024 rows and the native safety control; no fixture bytes or expected behavior were edited to make Rust pass.

The first full rounds each pass 1396 tests and all 36 gates, but independent final acceptance fails on an extractor setup error: inherited constant and adapter records need their own extraction schema, not the generic method/field/class helper. The schema is corrected without changing production Rust or any frozen fixture. Those rounds remain retained but are not accepted as the current immutable milestone. Fresh final rounds 3/4 repeat after the named verifier input changes and are accepted. The final verifier confirms that its own file is the only one of 524 inputs differing from those superseded snapshots; unknown member kinds still fail closed.

The historical training certification login failure remains genuine and unaccepted: `test_deep_pet_damage_ordered_control`, Windows I/O error 997, received `[-74]`. Earlier unchanged focused reruns/fragmented-reader checks do not establish a root-cause repair. New workspace rounds must execute that test; the 50 ms E2E threshold, internal concurrency and network diagnostic source remain unchanged. A passing round is not a claim that intermittent login 997 is resolved.

## Limits and reproduction

Only ordinary online buyer/peer players and actual map types are modeled. Java real creation clocks, malformed item creation, super/monkey/mask/chocolate/stone/Mafuba/Halloween/Mabu-protector effects, radar cards, nonhuman map-recipient behavior, complete controller/NPC/DAO/world-actor lifecycles, final publication/enqueue races and the intermittent login failure are not proven. Native safety behavior is not misrepresented as original malformed-data parity. The generic legacy hair-delivery helper remains unreachable from the guarded public hair gateway and is not separately claimed as parity.

Run `VERIFY_JAVA.ps1` to rebuild original Java into a fresh directory and compare frozen fixtures; run `VERIFY_RUST.ps1 -Round <new-name> -TestThreads 1` for full gates. Each outer worker is serial, while internal concurrency and timing requirements stay intact. Never edit source, fixtures or named verifier inputs during a validation round. `VERIFY_FINAL.ps1` requires two immutable accepted rounds, unchanged original reference inventory, fresh Java compilations, retained failures and zero new Clippy diagnostics.
