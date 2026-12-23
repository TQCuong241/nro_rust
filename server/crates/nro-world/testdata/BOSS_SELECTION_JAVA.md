# Java boss random-slot and attempt-timer reference

This scoped offline reference uses `../src` relative to the Rust workspace.
It does not run a server, instantiate real Boss/Zone constructors, connect to
a database, or establish complete target, movement, PK, or scheduler parity.

## Original source and adapters

The reference extracts 19 original members from five source files:

- `Boss.attack`, `getRangeCanAttackWithSkillSelect`, and `lastTimeAttack`.
- Both `Util.nextInt` overloads, scalar `getDistance`, and `canDoWithTime`.
- `SkillService.canUseSkillWithCooldown`, `ConstPlayer.PK_ALL`, and ten
  original Skill template/range constants.

Only `Boss.attack` and `Util.canDoWithTime` replace wall-clock calls with a
controlled clock. Complete source-file/member hashes and the adapted-member
hashes are recorded. Other extracted bodies/fields are unchanged.

Original `Util.nextInt` uses a seeded, counting subclass of the running JDK's
real `java.util.Random`. Its `next(bits)` override delegates to `super.next`
and counts calls, without replacing the algorithm. This executes JDK
17.0.12, not a hand-written Java random predictor or the prebuilt game class.

The Player/skill holders are inert. `getPlayerAttack` is a scripted target
supplier, not the original cached/random-target implementation. Targets are
absent, alive, dead, or outside melee range according to each input row.
`Util.isTrue` always returns false, suppressing random movement; the unused
movement and SkillUtil dependencies are inert adapters. PK is always the
original PK_ALL. The SkillService cast adapter invokes the original cooldown
predicate, records a successful slot use, and counts uses; it does not execute
damage, mana, packets, or the entire skill service. Separate mana/range and
skill-effect references continue to cover their previously documented scopes.

Consequently, this is a random-slot/attempt/cooldown reference with controlled
target inputs. It must not be presented as a full Boss.attack, target-RNG,
movement-RNG, PK-transition, or full server-global RNG execution.

The Rust driver now calls the production attempt, uniform-slot selection,
cooldown, and slot-use methods directly with those controlled target inputs.
It does not drive the integrated target cache or movement path with these
640 rows. Skill-effect regressions that need a specified victim explicitly
start with a valid cached target and a 6,000-ms timeout. Separate ordered-pool,
cache-identity, live player/pet dispatch, and source-hash checks are documented
in `BOSS_TARGET_JAVA.md`. Existing seed-prefix inputs describe only controlled
skill draws, not a joint target/movement/damage random prefix.

## Frozen fixtures

- `java_random_java.tsv`: 300 sequential observations, six seeds times ten
  mixed bounds times five draws. Seeds include zero, negative one, 4096,
  Long.MIN_VALUE, and Long.MAX_VALUE. Bounds include one, powers of two,
  non-powers, 23/42 slots, 2001, Integer.MAX_VALUE, and 1,073,741,825. The
  latter exercises rejection draws. Raw JDK draw counts are retained.
- `boss_uniform_selection_java.tsv`: 320 original-attack observations over
  four seeds and slot counts 1, 2, 3, 23, and 42, with always-live targets and
  zero skill cooldown. Strict 100-ms attempt boundaries and repeated slots
  are observed, rather than replacing random selection with alternation.
- `boss_selection_java.tsv`: 320 more observations over the same profiles,
  using null/dead/range-miss inputs and independent cooldowns of 3,000,000 ms,
  2,000 ms, and zero. The first two slots share a synthetic wire ID. Selected
  slot identity, current selected-slot history, cumulative uses, timer stamp,
  and random draws are retained even across failed attempts.
- `boss_selection_seeds_java.tsv`: two controlled input-setup rows found by
  real JDK draws. Seed 4096 produces the skill-only two-slot prefix 0,1; seed
  4100 produces 0,1,0,1. Integrated monkey/ordinary regressions now obtain
  their seeds from boss_zone_attack_java.tsv, which independently executes
  and verifies the joint target/movement/slot draws with those same seeds.

Templates, generated source, generator, and source/adapted-member manifest
are under `target/java-parity/boss-selection-sources/`. Red/green tests and
authoritative final gates are in
`target/java-parity/boss-selection-validation-2026-10-04/`. Fresh Java class
output regenerates all 940 observations and both seed rows unchanged,
normalizing only CRLF/LF. Five full-file hashes and 19 raw member hashes are
unchanged. Offline guards deny network, file write/delete/execute, and
SecurityManager replacement; Java 17 deprecation warnings remain in logs.

## Rust implementation and regression evidence

The bounded integer generator preserves seed scrambling, 48-bit state,
power-of-two multiplication, and signed-overflow rejection behavior. All 300
sequential JDK values and both prefix inputs are compared. Invalid internal
bounds return None without consuming the stream; this is the Rust API's
error representation, not a claim to reproduce Java exception objects or
unimplemented Random methods.

One World owns the stream. Boss slot draws share it rather than restarting
a per-boss generator. Direct simulations start from deterministic seed zero
and can use `World::with_random_seed`; workers seed once when enabling their
real-time clock. Production does not use a seed chosen to force alternating
slots. Clone preserves stream state, and phase/respawn reset does not reset
the world's generator. Other random game operations have not all been routed
through this stream yet.

Two runtime regressions fail before behavioral changes, with no compilation
errors: a Java repeated slot 0 is replaced by round-robin slot 1, and a null
target fails to stamp the attempt timestamp. Both then compare all 640 rows:

- Random selection is uniform over ordered slots, ignoring the unrelated
  weight field. Tests deliberately use weights zero and u32::MAX.
- A generic defined-skill attack attempt stamps its timer before target
  existence/aliveness, cooldown, or mana checks. The next attempt requires
  strictly more than 100 ms; a range miss still consumes the selected draw.
- Empty-recipient zones also update attempt time, but do not select a slot,
  consume a random draw, increment use count, or commit skill cooldown.
- Control, waiting, death, monkey preparation, and ongoing hold guards do not
  create an attack attempt. Previously implemented refill still occurs before
  these guards. Synthetic no-list fallback definitions keep their separate
  compatibility path and are not covered by the Java defined-slot claim.

A two-boss world regression checks that the first two choices use a single
stream, comparing the unordered choice pair and post-draw state. It does not
assert that HashMap iteration order equals Java manager registration order.

The old `boss_skill_selection_java.tsv` is unchanged. Its Java driver
explicitly supplies slots 0,1,0,1, so the Rust readiness/commit driver now
supplies those exact inputs instead of using incidental AI round-robin. Two
existing full monkey/ordinary runtime tests use joint Java-derived input
seeds, as documented in BOSS_TARGET_JAVA.md. Their effects and counter
semantics remain checked; the initial attempt clock is now 101 rather than
100 ms, and dependent damage/expiry clocks advance accordingly. Separate
coupled and production-Zone traces check actual movement/random-call order.

Empty-zone mana/range-miss tests now remove players with Zone.leave, checking
that both the entity map and cached recipients are empty. Previously clearing
only the entity map did not exercise the empty-recipient early return. The
implemented refill remains correct under this stronger check.

## Remaining scope

Original `Boss.getPlayerAttack` caches a random target with a strict random
5,000-7,000-ms period, invalidates dead or departed cached targets, and rejects
its own pet. Original `Zone.getRandomPlayerInMap` uses ordered notBosses,
including ordinary pets but excluding new pets/noninteractive NPCs, hidden
skins, and Mabu-hold states; it does not prefilter dead candidates. Rust now
uses an ordered mixed player/pet pool and identity-aware cache, documented
and independently verified in BOSS_TARGET_JAVA.md. Live Mabu producers and
boss-owned pets still exceed that accepted integration scope.

Base-path random movement is now verified separately; other global draws,
manager iteration ordering, complete PK lifecycle,
specialized boss variants, full dungeon flow, buff/stat/packet ordering, and
real multi-client behavior remain outside this verification. The wider goal
stays active; these green references do not establish all Java parity.
