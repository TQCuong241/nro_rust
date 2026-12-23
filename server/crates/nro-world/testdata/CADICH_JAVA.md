# CADICH: scoped Java reference

The Java root is `../src` relative to the Rust workspace. This reference covers
the SnakeWay `CADICH.attack` low-health branch, its preparation damage immunity,
its lethal-damage return value, and transformation packets. It is not a full
SnakeWay dungeon, boss scheduler, or Java server integration test.

## Original code executed

- `boss/boss_manifest/SnakeWay/CADICH.java`: four fields and complete `attack`
  and `injured` methods.
- `boss/Boss.java`: `getHead`, `getBody`, `getLeg`, and `chat`.
- `services/Service.java`: `chat`, `Send_Info_NV`, `sendInfoPlayerEatPea`,
  and `Send_Caitrang`.
- `services/EffectSkillService.java`: `sendEffectMonkey`.
- `utils/Util.java`: `canDoWithTime`.
- Complete current `player/NPoint.java`, `player/Player.java`,
  `utils/SkillUtil.java`, `utils/Util.java`, `consts/cn.java`, and
  `consts/ConstPlayer.java` are compiled into an isolated directory, without
  editing their original source. Other dependencies use existing Java build
  classes and `LIB_SALE.jar`; they are not claimed to be rebuilt from source.

`target/java-parity/cadich-sources/` contains the templates, generated reference,
generator, verifier, and the 16-member source/hash manifest. The reference only
rewrites the extracted wall-clock calls to a controlled clock and redirects
qualified exception logging to a test logger. Sleep advances the controlled
clock by 2,000 ms and attempts a piercing hit during preparation.

## Fixtures and adapters

- `cadich_npoint_java.tsv`: 152 direct stat-refresh vectors, including small
  values and signed-int saturation boundaries. The probe directly applies the
  transformation stat sequence; small values with no living HP below the
  trigger threshold do not claim to be reachable gameplay casts.
- `cadich_attack_java.tsv`: 108 attack-branch vectors for even/odd HP maxima,
  100/101/1,000 ms, prior-use flags, and missing/dead/living targets. Six casts
  provide 48 byte-exact transformation/chat/appearance/HP packets.
- `cadich_injured_java.tsv`: 24 vectors for preparation/no preparation,
  piercing/non-piercing, zero/nonlethal/lethal/large damage. Dodge is disabled
  and shield is inactive in these vectors.

Target lookup, movement, ordinary skill effects, death callbacks, and RNG are
controlled adapters. Normal RNG returns the first choice and does not take
the movement or special-stun branch. The stat refresh executes
the real current `NPoint.calPoint`; `Service.point` models its boss path by
calling that method and the extracted `Send_Info_NV`. Aura handling is inactive.
Wire skill IDs are synthetic `100 + template`, not catalog IDs. A separate
runtime regression checks catalog-projected skills and their original order.

## Important stat correction

The explicit temporary HP doubling in `CADICH.attack` is not the final maximum
HP. `Service.point` calls `NPoint.calPoint`, which recomputes level-one Monkey
HP from the base with +40%, attack with +4%, and critical stat 110. Current HP
is the temporarily doubled, signed-int-capped HP clamped to that refreshed
maximum. Thus a high-HP boss need not finish with full transformed HP. The
in-memory maximum can exceed `Integer.MAX_VALUE`, while wire HP fields saturate.
For an unmodified base of 100 HP / 100 attack, final values are 140 HP,
140 maximum HP, and 104 attack, not 200 maximum HP.

The transformation lasts 100,000 ms from completion, expires strictly after
its deadline, and does not change selected skill or skill cooldown history.
Its once-only flag survives reinitialization of the same object; constructing
a new boss resets it. Runtime identity is separate from canonical legacy ID.

## Safety and remaining scope

Both Java executables install an offline-only Java 17 SecurityManager denying
network permissions, file writes/deletion, process execution, and replacement
of that manager. They instantiate ordinary in-memory Players, not actual Boss
constructors or a Java server. No database, real accounts, or server restart is
used. The final run recompiles into fresh classes and checks 623 original source,
dependency, and jar hashes before/after. Java 17 emits expected deprecation
warnings for this test-only safety guard.

Validation logs are under
`target/java-parity/cadich-validation-2026-10-04/` (Asia/Bangkok local date).
The separate `BOSS_BASE_JAVA.md` reference now covers unbuffed static/dynamic
base projection and ordered-slot cooldowns; those are not part of this
historical CADICH-only validation.
The full original CADICH RNG, destructive-beam timer, random stun, movement,
PK/charging eligibility, dynamic instance base-stat projection, dungeon spawn
flow, and multiplayer client behavior remain outside this reference. In
particular, SnakeWay entry still uses a dependency placeholder in the Rust
server; this change does not claim to make the complete dungeon playable.
