# Java boss mana, refill order, and attack-range reference

This scoped offline reference uses `../src` relative to the Rust workspace.
It does not start Java/Rust servers, connect to a database, instantiate real
Boss constructors, or claim complete boss AI or dungeon parity.

## Original code executed

The following original members are extracted without changing their bodies,
normalizing only CRLF/LF:

- `SkillService.canUseSkillWithMana` and `setMpAffterUseSkill`.
- The leading Kaioken switch fragment in `SkillService.useSkillAttack`, up to
  the next Dragon case label. A wrapper switch supplies a default exit.
- `NPoint.setMp(long)`, `setHp(long)`, and `Util.maxIntValue(double)`.
- `Boss.update`, `BossStatus`, and the original `cn.readInt` field.
- `Boss.getRangeCanAttackWithSkillSelect` and scalar `Util.getDistance`.
- The original Kaioken, melee/projectile, and range constant fields in Skill.

The references use inert Player/NPoint/skill holders with only the fields
needed by those members. Rival is an inert subclass marker for the original
`isBoss && instanceof Rival` predicate. It is not a tournament boss and no
actual SuperRank/Rival constructor or skill list is executed. PlayerService
and Service only count calls; they do not build or send packets. Boss state
callbacks and `super.update` are counters, not implementations of the complete
Java lifecycle. The charging RNG adapter always returns false. No selection
or targeting RNG claim follows from this reference.

The source configuration is `cn.readInt=true`, checked before the mana run.
The fixtures do not establish parity for a long-stat protocol with that
setting disabled. Java uses signed long overflow before percentage division,
then the integer cap. Rust preserves that order instead of using a saturating
or wider percentage product. Negative intermediate values are included in
the boundary vectors, not advertised as valid gameplay stats.

## Frozen fixtures

- `boss_mana_java.tsv`: 216 observations of fixed/percentage/all-MP mana,
  unknown types, null selection, integer-cap/overflow boundaries, Kaioken
  division-before-multiplication, strict HP admission, Rival markers, and
  set-4/set-5 HP costs. It records admission, final MP/HP, and counter fields.
- `boss_refill_java.tsv`: 63 observations, nine original statuses times seven
  guard configurations. MP is reset to base `mpg=100`, not `mpMax=200`, before
  effect/new-skill/charging/hold guards. `prepareBom` returns before both
  `super.update` and refill.
- `boss_range_java.tsv`: 90 observations over nine templates and ten position
  pairs each. They include axis/diagonal boundaries, translated negative and
  positive positions, and the opposite signed-short coordinate extremes.

Java 17.0.12 recompiles both references into a fresh class directory and
regenerates all 369 vectors unchanged. Verification compares ten mana/order
members and twelve range members, including complete source-file SHA-256
hashes, before and after. The guards deny network, file writes/deletes,
external execution, and replacing the SecurityManager; expected Java 17
deprecation warnings remain in the logs.

Templates, generated sources, generators, and member manifests are under
`target/java-parity/boss-mana-sources/` and `boss-range-sources/`. Red/green
tests, fresh Java output, hash/fixture verification, and final gates are in
`target/java-parity/boss-mana-validation-2026-10-04/`. Earlier reference and
validation directories are not overwritten.

## Rust regression and implementation scope

Five initial mana regressions fail before behavioral changes: missing real
catalog metadata, no MP spending, wrong integer-cap behavior, no refill before
guards, and side effects/cooldown committed despite insufficient mana. A
separate range regression is red for `(0,0)` to `(100,1)`: Java distance is
100 and allows melee, while the old squared-radius test rejects it.

The corrected world path:

- Projects `mana_use` from the real SkillLevel and `mana_use_type` from its
  SkillTemplate for every resolved ordered boss slot, including instance
  definitions using the same projector.
- Refills base phase MP before empty-zone, combat-disabled, and control
  returns. Runtime MP-max changes do not silently increase the refill base.
- Checks mana and ordinary Kaioken HP eligibility before skill side effects.
  Rejection does not spend resources or commit that slot's cooldown.
- Spends MP once at each accepted damage, recharge, monkey, hypnosis, hold,
  and solar-flare commit. All-MP sets zero; percentage costs use current max
  MP. Ordinary Kaioken subtracts HP before applying outgoing damage and
  broadcasts the resulting boss vitals.
- Uses `distance_squared < (range + 1)^2` for the boss attack gate, equivalent
  to Java's floored square root for the world's signed-short coordinates.
  This is deliberately not a global change to player/pet/mob/AOE ranges.

The world compares all 185 selected, ordinary-boss, no-set mana/HP rows and
all 90 range rows. Additional tests cover 21 accepted branch/type combinations,
seven rejected branches, 16 controlled/empty/combat-disabled refill cases,
and successful cast -> cooldown -> next cast -> range miss -> empty-zone MP
state. A catalog regression checks metadata on all resolved projected slots.

The remaining 31 mana observations (null selection, Rival/non-boss markers,
and Kaioken activation sets) remain frozen Java evidence, not claims about
runtime paths that do not yet exist for WorldBoss. Rust currently exposes
SuperRank as an unavailable client feature; no ID-based Rival exemption is
invented. Boss self-destruct preparation is not implemented by this change,
so the Java `prepareBom` refill exception is documented but not claimed as a
verified Rust lifecycle. Counter fields do not prove packet byte parity.

Other open areas include random slot/target selection, PK/timer ordering,
specialized skills, AOE range semantics, dungeon dependencies/rewards, full
buff/stat ordering, and real multi-client behavior. Passing these references
does not mean all Java parity or the broader fix-all goal is complete.
