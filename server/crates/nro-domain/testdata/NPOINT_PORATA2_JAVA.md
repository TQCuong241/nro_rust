# Executed-original Porata2 point phases

The reference runs all 559 unmodified Java sources with the original library,
actual exported item/option catalogs, real Player/Pet/NPoint/PointFusion,
real SetClothes setup, and real item/option constructors. It does not replace
NPoint with a precomputed-stat class or pad unavailable templates.

## Frozen outputs

| File | SHA-256 |
| --- | --- |
| `npoint_porata2_cases_java.tsv` | `68E79706EDC62D05DE9DB0D67ACFA0BF4DC414F60C2268C94E798A2ACBC1BC73` |
| `npoint_porata2_stats_java.tsv` | `D3F47908C49F0455C4C7A5704574055F9EAF42CE75999FEF37A52821E83F8423` |
| `npoint_porata2_items_java.tsv` | `74DDD726A5BFF63B9CE87351F03B1D76B1B4BE6DBA9D530C11E11D934DAED684` |
| `npoint_porata2_tail_speed_java.tsv` | `E9B4BCE89C993CFB56C52374C9B91115A4975FE64FCA41FC2FD9159741278364` |

The first three files are an exact compact representation of 92,160 dependent
owner/pet pairs: 184,320 actor frames, 11,520 scenarios, pet types 0..11,
fusion modes 0/4/6/8, eight owner/pet Worldcup and Gogeta masks, 30 bag
profiles, and eight cold/warm/unfuse/refuse/bag-mutation phases. The 6,657
stat records and 36 item records deduplicate strings emitted after actual
Java calculations; they do not calculate or substitute expected statistics.
Profiles include no earrings, unrelated items, null bag slots, empty first
earrings, duplicate earrings, ordered percentages, signed values, seals,
and all 20 bounded arithmetic option families. Custom fusion coefficients
are 7/11/13; this supplements, not replaces, the six-profile coefficient
matrix. Native bag vectors are reversed on alternate frames to verify that
the first logical slot, rather than Vec storage order, selects the earrings.

The fourth file adds 5,760 pairs, 11,520 frames and 720 scenarios. Its 15
profiles cover body/bag options 117 and 156 around ordinary disciple damage,
every speed option (16/114/148), combined body/bag speed, first-earring
selection, signed speed, and a byte-wrapping speed case. Source speed values
in these bounded cases remain nonnegative. No native-safety projection is
applied to either matrix.

## Source ordering and native fixes

`NPoint.calPoint` applies options from the first non-null bag item 921 only
for owner fusion mode 8, before body options. Bag options are not body
equipment: they do not count toward Worldcup or clothes setup. Seal counts
from these options affect the following point pass, as do body seals.
`NPoint.setDame` adds ordinary disciple damage after Gogeta and before the
final sexy-damage increase and damage reduction. The native point base now
carries that ordinary damage at this stage instead of adding it again after
the final reductions. The cold owner path uses the same point calculator.

## Evidence and limits

`target/java-parity/porata2-full-source-validation` keeps unique immutable
Java/native rounds. `points-native-original-red-1` completes all 184,320
frames with 10,505 native actor mismatches. The initial prefix-option fix
leaves 768 attack mismatches. `tail-speed-native-pre-attack-fix-red-1`
completes all 11,520 supplement frames with 864 attack mismatches. These
are behavior-reds, not compilation or interrupted setup failures.
`points-and-tail-speed-fix-1` completes both matrices with zero mismatches,
two passed tests and no ignored tests. The whole domain preflight passes
58 tests; its first lint pass detects a new unused-helper warning, which is
repaired without a lint allowance. Final lint and wider regression evidence
must be inspected separately.

These tests observe eight statistics/vitals and both Worldcup counts.
Original Java's retained `levelBT` is recorded but native parity for that
unused public field is not proved. They do not execute UseItem/Pet fusion
controllers, pet factories, transport, JDBC/live databases, combat/healing
option effects, full overflow stress, or timers/cards/food/charms/monkey
interactions. In particular Rust's item921 dispatch, mode8 unfusion,
mode4 earring guard, and owner/peer publication still need separate fixes
and executed-controller evidence. No overall Java/server parity claim or
goal-completion claim follows from these point matrices.

The preceding coefficient/document-isolation proof stays immutable at
`target/java-parity/npoint-full-source-validation/fusion-coefficients-document-isolation-final-proof.json`,
SHA-256 `E00DB6ED9F4F9B1BD9FD94F53396200863180CC56A712A99A83737A3EA8F9681`.
