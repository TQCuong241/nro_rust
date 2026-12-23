# Java invisibility skin-state reference

This is an offline reference against `../src`. It does not run the game
server, access a database, or establish complete boss targeting parity.

## Source execution and adapters

The generator records 46 original members from seven complete source files.
Thirty-six fields/constants and six complete methods are extracted. Four
other members execute only explicitly recorded source fragments:

- `NPoint.addOption`: its option-105 case, independent of the parameter.
- `NPoint.setPointWhenWearClothes`: its active-card option-105 case, not
  the whole card selection, activation, or stat projection pipeline.
- `NPoint.resetPoint`: its `wearingVoHinh = false` statement.
- `Player.update`: its home-map/zone eligibility condition, not the whole
  player update scheduler.

The complete methods are `EffectSkin.updateVoHinh`, `Util.canDoWithTime`,
`Util.maxIntValue`, `MapService.isHome`, `SkillService.useSkillAttack`, and
`Player.injured`. Only three methods replace `System.currentTimeMillis()`
with a controlled clock. The generated member manifest retains complete
source-file hashes, parent-member hashes, fragment hashes where applicable,
and adapted-body hashes. The original Java files are never modified.

Player, Pet, NPoint, and Zone constructors in the reference are inert holders.
Damage/stat helpers, target callbacks, effect/packet senders, achievements,
and map services other than `isHome` are limited adapters/no-ops. The attack
reference calls the original inner `useSkillAttack` method directly with
null targets; it does not execute the outer cooldown/mana/PK admission path.
Its original stamina guards, skill switch, preparation toggles, and attack
clock postlude execute. The injury method runs its original branch order,
but damage figures are not a full Player/NPoint damage oracle. `isTrue` is a
controlled nonzero predicate for the dodge guard, not game RNG execution.

The running JDK is 17.0.12. Guards deny network, file writes/deletes/exec,
and SecurityManager replacement. Compiler/runtime deprecation warnings are
retained. UTF-8 compilation preserves original Vietnamese source strings.

## Frozen observations

Five TSV files retain 1,846 Java observations:

- `invisibility_timers_java.tsv`: 1,024 combinations of missing/present
  NPoint, equipment flag, initial stored state, both clocks, strict 5,000-ms
  boundaries, and clocks later than the controlled time.
- `invisibility_attacks_java.tsv`: 594 inner attack-method observations,
  ordinary player/pet/boss, 33 template inputs, two starting stamina values,
  and three sequential calls. Includes QCKK/laser preparation and release,
  the exact eleven-template whitelist, support/unknown templates, and the
  pet exhausting its one stamina after two entered calls. Attack stamping
  does not immediately clear the stored invisibility flag.
- `invisibility_hits_java.tsv`: 128 injury observations covering player,
  pet, boss, and absent attacker; ordinary/pet victim; zero/nonzero damage;
  death, isBattu, dodge, recent revival, and attacker Mafuba guards. Boss
  reset precedes dodge/revival/Mafuba rejection but follows death/isBattu.
- `invisibility_options_java.tsv`: 40 option/parameter vectors, including
  zero, negative, and integer extremes; both source option-105 fragments
  and the reset statement. This is not complete card/equipment stats parity.
- `invisibility_maps_java.tsv`: 60 role/zone/map eligibility vectors,
  including exact home maps 21 through 23 and adjacent maps.

Rust golden tests compare 1,714 observations: all timers and attack clocks,
56 ordinary-player injury skin outcomes excluding unsupported isBattu,
20 equipment option vectors, and 20 zone-present player/pet map vectors.
Other Java rows are preserved as evidence but are not claimed as runtime
coverage. The attack-clock component driver supplies admitted calls from
the recorded input role/stamina/phase, not the Java output flag. It does not
establish all production stamina/cooldown/mana admission parity.

## Rust state and regression scope

Player and ordinary pet maintain separate stored skin state and two clocks.
Option 105 comes from each entity's own equipment, not bag inventory or the
master's equipment projected onto its pet. Parameter value is irrelevant.
Active cards are not projected by this equipment helper.

Runtime equipment transfer and equipped-item discard explicitly synchronize
the projected combat-effect flags and current stamina with World, without
waiting for the next attack. Pet equipment transfer already uses SyncPet.
The real removal/discard regression checks the option-105 projection and
observes the existing stamina guard to prove that the full combat-state
command reaches World; it is not a direct inspection of a hidden skin flag.
The original failure and unchanged equipment packet ordering are retained.

A regular zone tick updates skin outside home maps, including when combat
is disabled or the entity has died. Effect cleanup, listing, accepted casts,
and equipment/stat sync do not themselves run a skin tick. Accepted attack
commits stamp only the Java whitelist; all four player target routes stamp
QCKK/laser preparation as well as release. Rejected preparation/cooldown/
mana/stamina/range casts leave the attack clock untouched in the tested
routes. Support skill 6 does not stamp. Ordinary pet attack commits have
their own clock, without inferring role from a negative entity ID.

Boss-to-player injury uses an explicit boss-origin helper. A living victim
is revealed and the hit clock is stamped before the existing dodge/damage
pipeline, including zero damage. Player, mob, and pet sources do not invoke
that helper. Tests cover actual boss attack dispatch, signed IDs, ordinary
pet accepted/cooldown paths, both preparation skills against mob/player/
boss/pet targets, equipment/stat sync, controlled detached-pet sync, and
map transfer without resetting clocks.

## Remaining scope

Boss target selection still uses nearest-live players. It has not yet been
replaced by the original ordered mixed player/pet roster and target cache;
this change alone does not make a boss correctly exclude invisible entities
from a new random target pool. Adding a visibility predicate to nearest-live
selection would not reproduce Java: a cached, living, same-zone target is
not re-filtered for invisibility until cache refresh. Mabu hold flags and
boss-to-pet damage/event dispatch are also pending.

isBattu, complete damage admission, global player/boss scheduler order,
full card projection, bots, absent-zone pet skin ticks, pet slot-7 casts,
all specialized bosses and packet ordering remain outside this reference.
No claim is made that all game behavior matches Java.

Generator/template/manifest and fresh verification scripts/logs are under
`target/java-parity/invisibility-sources/` and
`target/java-parity/invisibility-validation-2026-10-04/`. The original
option-105 runtime failure is retained before the production fix. Final
Java verification regenerates all frozen outputs from fresh classes and
rejects source/member hash changes.
