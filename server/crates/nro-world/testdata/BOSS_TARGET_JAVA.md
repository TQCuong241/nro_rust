# Java boss target, identity cache, random stream, and movement

This reference uses the original game sources under `../src` relative to the
Rust workspace. Fresh validation occurred on October 5, 2026 (UTC+7) with
JDK 17.0.12, extending the October 4 target/cache baseline.
It does not run a game server, use accounts or a database, or establish full
Boss/SkillService/global-scheduler parity.

## Source extraction and actual execution

The generator extracts 57 original members from seven original files:
`map/Zone.java`, `boss/Boss.java`, `utils/Util.java`, `utils/SkillUtil.java`,
`services/SkillService.java`, `skill/Skill.java`, and `consts/ConstPlayer.java`.
Full-file, member, and clock-adapted hashes are preserved in
`target/java-parity/boss-target-sources/SOURCE_MEMBERS.json`.

The executed original methods include Zone.addPlayer/removePlayer/
getRandomPlayerInMap, Boss.getPlayerAttack/attack/getRangeCanAttackWithSkillSelect/
moveToPlayer/moveTo, Util's bounded/range int and long overloads, getOne,
isTrue(long,long), distance/time predicates, SkillUtil.isUseSkillChuong, and
the original SkillService cooldown predicate. Only wall-clock expressions
are redirected to a controlled clock; target and probability functions are
not scripted or replaced by `isTrue=false`.

A CountingRandom delegates `next(bits)` to the running JDK's real Random and
counts raw draws. Six seeds include negative one, zero, one, 4096, and both
signed-long extremes. The local JDK source zip and the normalized entries for
Random.java, RandomGenerator.java, and RandomSupport.java are separately
hashed in `verified-java-reference.json`. They are source records, not extra
extracted game members or a claim that Rust's long/movement RNG is ported.

Constructors are inert holders with explicit role/death flags. The movement
adapter assigns requested coordinates directly; it does not reproduce the
full PlayerService geometry/admission pipeline. The SkillService adapter
runs the original cooldown predicate and counters, not mana, injury, packets,
or their random draws. checkPlayerDie is a counted callback. The pool driver
adds a null sentinel directly to notBosses to exercise the original null
guard; Zone.addPlayer(null) itself ignores null. Ordinary pet masters may be
outside the test zone, so this is not a full pet-AI lifecycle oracle.

An offline guard denies sockets, file writes/deletes, child processes, and
SecurityManager replacement during execution. JDK deprecation warnings are
retained. Original game/JDK files are never changed.

## Frozen Java observations

Four UTF-8/LF TSV files retain 3,216 observations:

- `boss_target_pool_java.tsv`: 1,152 ordered-pool selections over six seeds,
  32 visibility/Mabu masks, and six successive calls. Living/dead ordinary
  players and ordinary pets remain eligible; new pets, NPCs, bosses, and
  null entries do not enter the selectable pool.
- `boss_target_cache_java.tsv`: 840 selections over six seeds, ten profiles,
  and 14 phases. Covers strict TTL equality/expiry, cached hidden/Mabu
  retention, death, null boss zone, departure/rejoin, same-object immediate
  return, same-ID replacement object, empty pools, and post-pick own-pet
  rejection. Profile 8 is an ordinary player, not a new pet; new-pet pool
  exclusion is in the separate pool/attack setup.
- `boss_target_random_java.tsv`: 360 mixed unbounded ints/longs, getOne,
  bounded longs, and rejection draws, including `(1L << 62) + 1`.
- `boss_target_attack_java.tsv`: 864 coupled target/slot/movement traces over
  six seeds, 1/2/7 slots, two roster profiles, and 24 frames. Keeps movement
  and RNG calls on cooldown rejection, movement requests, and PK changes.
  Its damage/mana/packet/geometry limitations remain those described above.
- `boss_zone_attack_java.tsv`: 847 observations across 77 scenarios, driving
  the actual Rust Zone path. Includes initial 100/101-ms boundaries, cached
  and same-ID replacement targets, two-slot monkey/ordinary skill inputs,
  cooldown rejection, explicit mana rejection, out-of-range movement, and
  PK_NON/PK_ALL changes. The Java harness still uses the original Boss.attack,
  target getter, range, movement, RNG methods, and cooldown predicate. Its
  additional manaBlocked flag is an explicit rejection adapter, not execution
  of original SkillService mana logic. This is not a Java damage oracle.

Frozen SHA-256 values:

| Fixture | SHA-256 |
| --- | --- |
| pool | `2E8AA58026E47417C4726C0CCA5F4C84A73B80750C2580420AF9E7DD79DE3ED3` |
| cache | `239D465684094FD7F976F9030EBFE6155B973F0B8AF67858B169409106CBCA7C` |
| random | `2792DAE0218E67F3CE7509F1A2FC045763F4BDD3952FFD5929E7C8500C8CCF56` |
| attack | `4E90670AFBD7813B435588ABCEDD2298410C0ABC22BCC409258BAF7D32437BC4` |
| zone | `156A11D6F4D536637375A6B1A482D4742BBDC9DBC20A21C04F50186B17B04210` |

## Rust coverage and live integration

Rust compares all 1,992 pool/cache observations, including IDs, ordering,
dead-target returns, cache identity, clocks/TTL, and raw bounded-int draw
counts. Null/role admission in the pure pool driver is represented by an
already-admitted non-null roster; Rust entity types cannot contain a null
entry. Six additional integrated Zone choices use the cache fixture's
profile-0/phase-0 rows and verify actual player/pet damage dispatch.

Rust additionally compares all 360 mixed int/long observations and all 864
coupled target/slot/movement rows, including raw draw counts and rejection
draws. The unbounded nextInt, signed-bottom nextLong, JDK17 bounded-long
rejection, getOne parity choice, and isTrue use the world's shared JavaRandom.
The 864-row driver uses the same prepare_base_attack method called by Zone;
its service/callback counters retain the documented cooldown-only scope.

All 847 additional rows execute Zone.update_bosses, comparing cached identity
and timers, selected slot/wire ID, attempt/use counters, final positions,
movement events, PK, and total raw draws. Movement occurs before cooldown or
mana admission, including rejected casts. The caller checks range before
movement; an initially out-of-range attempt can move but does not cast that
frame. A non-PK boss does not consume attack RNG or stamp an attempt. Initial
clock 100 does not enter; 101 does, and entered attempts stamp both clocks
even when casting is rejected. Presence packets report the stored PK type,
with waiting bosses reported as PK_NON.

Monkey/ordinary regressions now source their setup seeds from the joint
Zone fixture, not the skill-only prefix fixture. The original seeds 4100 and
4096 are unchanged; their actual joint movement/RNG traces validate the
intended prefixes. A bounded Java search found seed 26 as a separate explicit
edge-case input: the first cached melee attempt moves from (0,0) to (-58,-92),
outside the 100-unit melee range. Production never substitutes that seed.
Twenty-four Rust player/pet, defense, shield, and map regressions verify that
the resulting miss still calls injury with raw zero and commits slot use.
Zero input can still injure through defense or shields; map 113 exempts the
post-move melee miss, while instance shields still deal ten. These injury
expectations come from source inspection, not executed full Java injury.
The verifier separately records full-file/member hashes for Player.injured,
NPoint.subDameInjureWithDeff, SkillService.useSkillAttack, and MapService's
instance predicate, explicitly marked as unexecuted source checks.

Production keeps join order separately from sorted network recipients and
uses clone-preserving Arc identity markers for players and ordinary pets.
Movement, clone-based commits, sync, and same-object return preserve the
marker; construction of a replacement actor does not. Cache invalidation
occurs when the getter observes a dead/missing/different object, not eagerly
on leave, so an immediate same-object return can preserve the cache.

Refresh uses strict elapsed > TTL and an inclusive 5,000..7,000-ms timeout.
An empty pool consumes a timeout draw but no candidate draw. Cached living
same-zone targets are not re-filtered for invisibility or Mabu flags. The
selected snapshot is used for hypnosis, hold, teleport, and damage rather
than another nearest-player search. BossPetDamaged is distinct from mob
damage and carries owner-session and combat-version metadata, an explicit
boss actor, negative pet target ID, owner HP persistence, and death cleanup.
Regression tests check packet bytes, stale/wrong-zone/wrong-pet/old-session
rejection, removed-pet rejection, skin clocks, shield hits, and pet controls.

The earlier red hidden-only probe returned Java null but one Rust boss hit.
Its source and red logs are retained. Recompiled against the repaired world
library, that same assertion requires zero Rust hits; fixtures and expected
results are not changed to obtain a pass.

## Scoped off-map home-pet boss damage

The ordinary GOHOME pet remains in the mixed boss pool even when its owner
is on another map. Zone retains BossPetDamaged as a state event with empty
recipients; only its network routing follows the pet's observer zone.
The runtime tracks the pet's zone from PetJoined/PetLeft separately from
the owner's location. Pending join/leave events in the same batch participate
in validation before application. Accepted pet HP updates mark the owner's
snapshot dirty independently of packet recipients. Invalid boss-pet events
are removed, not merely given empty recipients, so they cannot persist HP.
Application rechecks the source zone, pet ID and owner session, and HP version
guards remain in force.

A source-backed regression sends the real -108 GOHOME request, waits for
the worker's two-second move to the home map, and applies explicit boss-damage
input with an away owner. It covers an observer, no observers, and a home
join plus damage in the same batch. Only home observers receive -60 packets;
owner HP/map remain unchanged while pet HP saves through the memory repository.
Wrong map/zone/pet ID, old session, stale version, and legacy-zero version are
rejected and cannot alter the saved HP. A separate core regression uses the
actual World home transition and Zone boss attack with no home-map players;
it checks the pet's HP and the emitted empty-recipient damage event.

The runtime damage input is explicit, not full executed Java damage. Nine
additional original source/member hashes cover Pet's master reference,
goHome/joinMapMaster, the ordered pool/cache getters, Player.injured,
NPoint.subHP, the -60 attack method, and PlayerDAO.updatePlayer's saved pet HP.
CHECK_HOME_SOURCES.ps1 marks every one as executed=false and compares before/
after records. It never invokes the Java database or real game server.

## Boundaries still open

The defined-skill base path now uses stochastic Java movement before
admission. Cadich and synthetic empty-skill compatibility paths still have
separately scoped behavior; this does not establish their complete attack
overrides. Existing controlled-policy golden tests remain a distinct scope.
Full Java damage/global random-call order, manager iteration order, PK
lifecycle producers, map geometry and int-to-i16 coordinate boundaries
remain open. The new fixture's mana rejection is deliberately adapted, and
its use counters do not prove packet or injury parity. This patch must not
be presented as full Boss.attack or full game parity.

Mabu restriction fields are represented and compared by the component
driver, but the Java live Mabu-hold producer is not fully ported. The current
WorldPet ownership model supports ordinary-player masters, not boss-owned
pets: own-boss-pet rejection is a component oracle check, not a new live
boss-pet subsystem. isBattu, complete inherited Player/NPoint pet damage,
special bosses, dungeon/SnakeWay flows, and multiple real clients remain
outside this acceptance scope. The overall repair goal stays active.

The scoped boss-to-GOHOME HP/packet/persistence path is accepted as described
above, not all home-pet behavior. The subsequent current-child alias slice
removes the boss-HP owner-zone fallback and checks captured actor/session
ownership independently of visibility. World-assigned event sequences keep
stale join/leave replies from undoing newer stamped presence. See
`crates/nro-server/testdata/PET_ACTOR_JAVA.md` for executed Java members,
routing adapters, real World source-path checks, and acceptance boundaries.
Other injury/vitals/progression event ownership, authoritative fusion HP/stat
reconstruction, arbitrary concurrent network sending, and wider command/tick
interactions still require broader lifecycle verification.

## Reproduction and retained evidence

From the Rust workspace, the fresh verifier is
`target/java-parity/boss-home-validation/VERIFY_JAVA.ps1`.
It regenerates source, checks the original before/after member records,
compiles into a new class directory, and compares all five TSV files without
rewriting the frozen fixtures. The template and generator live under
`target/java-parity/boss-target-sources/`; the additional Zone methods and
generator are in `target/java-parity/boss-movement-sources/`.
`VERIFY_RUST.ps1` retains separate
workspace/doc/clippy/probe/bootstrap/parser/manifest/diff logs and compares
warnings against the prior target/cache baseline rather than overwriting it.
The home validation's comparator uses the accepted movement batch as its
baseline. CHECK_HOME_SOURCES.ps1 retains separate unexecuted source checks.
The earlier baseline, initial 836-row exploratory output, failed compilation,
failed assertions, and source-check failure remain in separate retained logs.
