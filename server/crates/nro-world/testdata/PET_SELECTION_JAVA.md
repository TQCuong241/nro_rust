# Pet selection Java reference

Local verification date: 2026-10-04 (Asia/Bangkok).

`pet_selection_java.tsv` contains 4,442 vectors emitted by Java 17.0.12:

- 3,000 support-chain cases with list lengths 0–7, empty slots, disabled slots 5/6, slot 7, cooldown/KI/HP gates, existing Monkey/Shield/egg states, and absent/mob/player/boss targets.
- 720 normal Protect and 720 normal Attack cases for mob/player/boss targets, distances 0/50/51/100, empty or learned slot 2, blocked cooldowns and insufficient KI.
- Two slot-7 cases where `useSkill` rejects the cast but the original `useSkill7` still short-circuits the normal attack.

Each row records mode, list length, templates in slots 2/3/4/7, cooldown mask, HP, KI, target kind, distance, existing effect, selected slot, selected wire ID, accepted template trace and the support helper result. `-2` means null selection; `-1` is the real empty-skill wire ID. Fixtures initialize selection to slot 1 when it exists, to test replacement of an existing selection. Runtime construction separately retains Java's null initial selection.

The Rust regression checks selected slot, selected wire ID and the accepted template trace. The Java program also verifies that removing the skill list and attempting missing support slots does not replace the selected object. Separate Rust regressions cover live/detached SyncPet and snapshot round trips after list replacement, distinct cooldowns for duplicate templates, and the empty selected ID in Monkey reversion.

## Source provenance

The reference harness is saved in `target/java-parity/pet-selection-sources/`. `GENERATE.ps1`, `SOURCE_EXTRACTION.ps1`, `VERIFY_SOURCE.ps1` and `SOURCE_MEMBERS.json` preserve and verify full-source SHA-256 and LF-normalized member hashes against the adjacent original Java tree.

It executes 13 unchanged original methods, 10 constant fields, four original normal-attack branches and one original useSkill readiness guard. These include `Pet.useSkill3/4/5/6/7`, `Pet.getSkill`, empty-skill creation, the original mana/cooldown predicates, current HP/KI percent getters, the clock predicate and integer clamp. The support chain wrapper reproduces the source short-circuit expression. The four normal branches are exact source fragments from both Protect and Attack; they are not a rewritten Java algorithm.

`EmptyPetMonkeyPacketReference` runs the unchanged Monkey-down/end-charge/Monkey-effect and appearance packet methods from the previously verified `boss-monkey-sources` harness. Six pet/selection cases verify 24 transformation packets, including selected ID -1 and a separate Monkey ID 86. The earlier generated sources and original Java source hashes remain unchanged.

## Deliberate limits

This does not execute the entire `Pet.update`, Java server scheduler, production target finders, combat damage implementation, stat refresh, persistence, networking or real clients. Target lookup, movement RNG, callbacks and successful skill effects are adapters; movement RNG is deterministic. The useSkill adapter runs the original readiness guard plus original mana/cooldown predicates, records accepted calls and deducts the fixed test KI cost, but does not implement Java combat damage. Selected wire IDs are synthetic `100 + template`; these vectors are not catalog/skill-level parity tests. The fixture mana mode is fixed cost 10 with max HP/KI 100.

The first reference draft omitted the internal useSkill cooldown guard, falsely recording accepted casts for Attack's ranged-mob branch. That adapter was corrected using the original guard before retaining this fixture; Rust cooldown checks were not weakened to match the faulty adapter. Full source/member hashes are checked before and after running references. No Java server source is modified.

All slot-7 specialized skill effects, recharge RNG/count behavior, all skill levels, targeting/friendly-fire rules, movement and packet ordering beyond the selected transformation packet subset still require further parity work. Passing these vectors is not evidence that all pet or server behavior matches Java.
