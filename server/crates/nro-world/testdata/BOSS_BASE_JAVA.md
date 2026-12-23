# Java boss base and ordered-skill reference

This is a scoped offline reference against `../src` from the Rust workspace.
It does not execute a Java server, dungeon manager, or complete boss scheduler.
Validation uses the Asia/Bangkok local date, 2026-10-04 (2026-10-03 UTC).

## Original code executed

- Complete `Boss.initBase` and `Boss.initSkill` method bodies.
- Complete `SkillService.canUseSkillWithCooldown` and `Util.canDoWithTime`.
  Only the latter's wall-clock call is redirected to a controlled clock.
- The original RobotVeSi skill matrix, TreasureUnderSea TrungUyXanhLo
  `FULL_DEMON` field, and eight `FULL_*` fields from Java `BossesData`.
- Current complete `NPoint`, `Player`, `SkillUtil`, `Util`, `cn`, `ConstPlayer`,
  `BossData`, and `Skill` classes, compiled into a fresh output directory.
  Other dependencies use the existing Java build classes and library jars;
  they are not claimed to be rebuilt from source.

The templates, generators, source/member SHA-256 manifests, and initial logs
are in `target/java-parity/boss-base-sources/`. Final validation is in
`target/java-parity/boss-base-validation-2026-10-04/`.

## Frozen fixtures

- `boss_base_java.tsv`: 330 vectors combining 11 nonnegative HP bases,
  six nonnegative attack bases, and five initial MP values. Each records
  current/max HP and MP, attack, base MP, gender, and initialization counters.
- `boss_skill_profiles_java.tsv`: 23 ordered RobotVeSi slots and seven
  TreasureUnderSea Demon slots. Every slot is a distinct Skill instance.
- `boss_skill_static_arrays_java.tsv`: 56 slots from the eight original
  seven-level `FULL_*` fields, including Lien Hoan template 17.
- `boss_skill_cooldown_java.tsv`: 96 first-use and controlled-time observations
  for cooldowns 0, 1, 49, 50, 51, 100, 60,000, and 3,000,000 ms.
- `boss_skill_selection_java.tsv`: four calls alternating two distinct slots
  with the same wire ID but cooldowns 1,000 and 2,000 ms. Both first uses are
  accepted independently; both later uses remain cooling independently.

All 516 rows are regenerated from freshly compiled Java 17.0.12 and compared
with the checked-in fixtures. LF/CRLF is normalized; values are not changed.
Final verification also checks 632 original source/dependency/jar hashes and
14 extracted source-member hashes. Expected Java 17 SecurityManager
deprecation warnings are retained.

## Adapters and exact claims

The references instantiate in-memory Players marked as bosses, not real Boss
constructors. The base reference uses the original BossData constructor,
chooses HP-array index zero, has no equipment, buffs, or zone, and counts
`initSkill`/`resetBase` calls instead of executing those callbacks. NPoint's
stat refresh is the real current implementation.

For the nonnegative unbuffed bases tested here, Java caps HP maximum and attack
base at `Integer.MAX_VALUE`, keeps zero attack zero, and sets boss base/max MP
to 31,072,002. Static Rust projection rejects a missing or nonpositive initial
HP instead of inventing a living ten-million-HP boss. Dynamic definitions
retain zero HP and are subject to normal World registration validation.
Rust regressions compare the projected max HP, max MP, attack, and gender;
they do not claim that every recorded Java callback/current-MP field is
implemented by the Rust factory.

Skill references execute the real SkillUtil and Skill copy constructor with
in-memory catalog templates. Wire IDs are synthetic `100 + template * 10 +
point`, and default catalog cooldowns are `5000 + point`. These are not real
catalog or packet IDs. Separate Rust tests resolve each ordered slot against
the actual game catalog and preserve that level's real cooldown and wire ID.
Missing third arguments serialize as the explicit `-1/-1` level-default
sentinel; an explicit zero cooldown stays zero. No 100-ms minimum is imposed.

Robot canonical IDs -8, -9, -10, and -11 use prototype -8 metadata, matching
the Java constructor and four-instance spawn loop. Their canonical and
runtime identities stay separate. Unknown IDs are not heuristically aliased.
Cooldown history is keyed by ordered slot, not by a possibly duplicated wire
ID, and selection/history reset at phase reinitialization and respawn.

Fixing cast/static-array/addArray resolution restores 658 default-cooldown
slots in 47 phases across 41 generated manifests. All those slot pairs are
backed by the original Java FULL_* observations and are separately checked
against the real Rust catalog. This is metadata/ordered-skill projection
validation, not an execution of all 41 original boss AI classes. Its retained
baseline had 49 dynamic phases, including five unresolved AWN clan helpers.
The subsequent `AWN_CLAN_SKILLS_JAVA.md` reference executes those original
`generateSkills(...)` methods and resolves another 210 ordered slots. Current
inventory is 337 manifests / 364 phases, with 44 dynamic phases; this does
not retroactively broaden the original base-reference validation scope.

## Strict cooldown correction

Java accepts a cast only when `now - lastUse > cooldown - 50`, not at equality.
For cooldown 50 ms, elapsed zero is still cooling. Cooldowns below 50 ms
are ready at elapsed zero. First-use vectors run at epoch 1,700,000,000,000 ms
with Java's initial last-use value zero; Rust's absent history represents
that first-use state. The four-call controlled-slot trace uses the same epoch
plus relative times. Java explicitly selects its input slots 0, 1, 0, 1;
Rust's test now explicitly supplies those same input slots and relative times
to its readiness/commit helpers. This fixture does not prescribe a random
AI selection sequence. Seeded live selection and attempt timing are checked
separately by `BOSS_SELECTION_JAVA.md`.

The older boss-monkey `stableCooldown` adapter assigned
`lastUse = before - elapsed - 1`. Its observations therefore measured
elapsed-plus-one and did not establish readiness at the exact boundary.
That historical harness and fixture are preserved; their earlier boundary
claim is superseded by this controlled-clock oracle. Expectations are not
loosened to make Rust pass.

## Safety and remaining work

Both executables install an offline-only Java 17 guard before probe setup,
denying network permissions, file writes/deletion, process execution, and
replacement of the guard. No real account, database, original-source edit,
or production server restart is used.

Java `initBase` clamps existing MP but does not fill it. `Boss.update` refills
base MP before its effect guard; complete refill/spend/eligibility scheduling
is still outside this reference. HP-array RNG beyond index zero, randomized
cooldown ranges, full target/skill selection RNG, dungeon flow, specialized
boss behavior, and multiplayer/client validation also remain open.
