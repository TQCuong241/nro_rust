# AWN clan boss generated-skill reference

This scoped offline reference executes the original `generateSkills` methods
from five AWN Java clan boss classes. It verifies skill-matrix extraction and
the Rust static/instance projections, not complete clan dungeon gameplay.

## Original source

The AWN root is `../../AWN_Version/src` relative to the Rust workspace.
The five classes are under `nro/boss/Anw/BossOfTheGangs/`:

- MiNuongClan, canonical ID -182.
- ThoBunmaClan, canonical ID -181.
- MabuClan, canonical ID -180.
- XenBoHungClan, canonical ID -179.
- FideClan, canonical ID -178.

Each unchanged original method creates three-column rows for the constructor's
six template arguments, in their original order, with points 1 through 7 and
an explicit cooldown of 800 ms. The original constructor call fragments,
six Skill constant fields, and five BossID constant fields are also extracted.
No table of Rust expected skills is used to construct the Java output.

The original methods are compiled inside inert reference classes. No actual
Boss, Clan, Zone, manager, or Java server constructor is invoked. Only the
copied primitive helper bodies run; this does not claim to compile or execute
the complete AWN skill service or boss hierarchy.

## Fixture and regression scope

`awn_clan_skills_java.tsv` contains 210 rows, 42 ordered slots per boss. Each
records profile, canonical ID, slot, template, point, cooldown, and row width.
Java 17.0.12 recompiles the reference into a fresh class directory and produces
the same fixture values, normalizing only LF/CRLF.

Three Rust regressions fail before production changes and then pass:

- Generated manifests preserve every original template/point/cooldown row,
  source identity, 42-slot count, and resolved phase flag.
- Static skill projection resolves every slot against the real game catalog,
  retaining the correct wire ID, point, and explicit 800-ms cooldown.
- Prepared instance definitions preserve canonical/runtime identity and all
  ordered slots instead of falling back to an empty skill pool.

The generator reads the complete helper body rather than assuming a method
named `generateSkills` has a particular behavior. It recognizes the verified
pure foreach/inclusive-point-loop shape, validates capacity against the point
count, derives bounds and cooldown from source expressions, and preserves
duplicate arguments. Changed/unsupported bodies remain unresolved. An unknown
helper taking a literal matrix cannot masquerade as that literal argument.
Parser tests cover renamed locals, changed bounds, explicit zero cooldown,
empty arguments, added mutation, mismatched capacity, and nested addArray/cast
wrappers. Their synthetic namespace is separate from actual AWN constants.

The manifest baseline generated before changes is identical to the working
copy. Regeneration changes only these five profiles: 210 added slots and five
resolved flags. Inventory remains 337 manifests / 364 phases; dynamic count
returns from 49 to 44 because the five helpers are now actually resolved.
The preceding 658 default-cooldown slots and their fixtures remain unchanged.

## Provenance and safety

Templates, extraction scripts, and the 21-member/fragment SHA-256 manifest are
under `target/java-parity/awn-clan-sources/`. Validation, original-source hashes,
manifest delta, fresh Java classes, and red/green logs are under
`target/java-parity/awn-clan-validation-2026-10-04/`.

All seven original Java input files retain their SHA-256 values before/after,
and all 21 extracted members/fragments are rechecked. The Java 17 reference
installs an offline guard denying network permissions, file writes/deletion,
process execution, and replacement of the guard. Expected SecurityManager
deprecation warnings are retained. No original Java edit, real account,
database, or production server restart is used.

## Remaining scope

The helpers and projections are now verified; clan entry, spawn ownership,
targeting, AI RNG, combat eligibility, mana refill/spending, effects, rewards,
and multiplayer/client behavior are not established by this primitive-matrix
reference. The wider goal remains active. `BOSS_BASE_JAVA.md` documents the
separate base-stat/ordered-slot cooldown reference.
