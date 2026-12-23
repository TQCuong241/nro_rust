# Original Fide map-5 menu and live boss-hunt display

The full repair goal stays active. The previous boss-hunt counter proof describes
the earlier 1334-pass/408-hash tree, not these menu/test changes. This stage's
authoritative acceptance artifact is
`target/java-parity/fide-menu-validation/final-proof.json`, created only after
two complete unchanged-tree rounds satisfy the inherited and added gates.

## Actual failures and changes

The first focused test attempt stops on two overlong fixture names before opening
any NPC menu. Those setup failures are retained in actual-fide-menu-java-red.log
and are not counted as gameplay failures. Shorter valid names preserve all checks.

actual-fide-menu-java-confirmed-red.log contains two genuine failures. The actual
Runtime map-5 Fide menu differs from original Java at all nine signed BHM profiles:
its generic title never includes the player's counter, and three option labels
have different newline/space placement. A real World base boss death takes BHM
MAX to MIN without changing the wallet; the encrypted outbound menu still has
the stale generic title before the fix. Both failures occur after normal player
activation; they do not rely on fabricated unauthenticated death events.

The Runtime title now uses the active snapshot's independent signed BHM value,
with the original colors, punctuation and wording. The content registry retains
its five actions and changes only the three mismatched labels to Java's exact
strings. The ordinary base-menu ticket and selection mapping are preserved.

The actual handler compares command32 and its entire UTF payload against fresh
original Java at MIN, MIN+1, -40, -1, 0, 1, 40, MAX-1 and MAX. All player profile
fields and balances stay unchanged while opening the menu. Selection3 still
opens actual shop29 without debiting any balance. A second test kills a real
registered World boss, consumes its authentic base reward, opens Fide and carries
the expected MIN-counter menu through Runtime queues and encrypted loopback TCP.
It receives no currency/extra packet and cloned reward replay stays silent.
These are actual World/handler/outbound checks, not full application-server or
inbound client-session integration.

## Fresh original Java oracle

`crates/nro-server/testdata/fide_menu_java.tsv` contains 180 original reference
rows, SHA256
`63C6FDB8013EC43B273E8D66BEC148E5F7468397059C8238A92FD61EA0C29433`.
Nine signed counter profiles cross maps5/153/0/21/999, admitted/denied flags and
both Namek-war flags. The source executes Fide's unchanged constructor and full
openBaseMenu body, Npc's unchanged createOtherMenu byte-writing method and the
complete unchanged PlayerEvent class, plus two extracted original constants.
Five original files yield six source/member records. DataOutputStream supplies
the real bytes. The actual BASE_MENU constant is31072002, not an invented zero.

Player/Npc shells, admission, task callback capture and message cleanup/transport
are authored adapters. PlayerEvent uses its actual constructor reference and
same-ID successor objects remain untouched. This does not execute the full
original Player/Npc constructors, canOpenNpc checks, TaskService task mutations,
Fide.confirmMenu, shop purchase or Namek-war lifecycle. The 180 rows capture those
original menu branches; Rust comparison here covers the nine distinct admitted
map-5 display profiles, not every remaining war/admission branch. Native registry
base-menu state is not falsely asserted equal to Java's literal internal index.

## Acceptance and remaining work

The verifier requires two independent1336passed/0failed/12ignored/35suite rounds,
Domain48/Persistence117/Runtime403/World325unit+1integration,25zero gates, unchanged
Clippy21/21/0 and the unchanged50ms E2E threshold. Thirteen freshly compiled Java
reference families execute16254cases per round in26distinct directories. Four
snapshots must equal the current discovered Rust/Cargo/TSV/named-script inventory;
Fight/Mabu-home/reward/BHM/Fide original source/member records are checked across
both rounds/before-after/current originals. Both final-round-1 and final-round-2
are executed and accepted. Final aggregation confirms415 discovered hashes match
all four snapshots plus the current inventory, and the original source/member
records match both rounds and current sources. The proof explicitly retains
goal_complete=false; the focused tests alone do not certify the rest of Fide,
purchase, war, admission or task lifecycles.

Dedicated SHOP_DIEMSANBOSS purchase remains disabled; this menu fix does not claim
it is migrated. Read-only audit identifies actual shop29's Xu Chill item1705,
option76 price5 and cost0. Original purchase reads the last option76, checks any
empty bag slot before price/balance, subtracts BHM only for a positive affordable
price, removes purchase-only options76/39/249 during item creation and refreshes
the shop after the bag and success notice. Original item1705 stacking has its own
100000000 guard. Those decisions and actual item/bag/wire delivery still need an
executed original purchase/inventory oracle, not generic cost/currency routing.

Read-only source inspection also shows that original sendItemBag packs occupied
items through original sortItems and skips empty records, while the existing
Rust updater writes -1 for empty slots. This has not yet been independently
executed or resolved; it must not be hidden behind a synthetic matching adapter.
Original TaskService eligibility, concurrent menu/reply ownership, complete
Fide confirmation/war state, other rewards/drops/tasks/pets, detached settlement,
target/stat/scope revisions, NPC/map flows, RNG, slow-I/O/live-DB and default-
parallel performance remain open. No speculative historical wallet migration,
original Java edits, real server/liveDB, commits/branches/resets, subagents or
whole-repository formatting are introduced.

## Later purchase milestone

The earlier statement that BHM purchase remains disabled describes this document's historical Fide-menu certification. Dedicated ordinary Xu Chill purchase is subsequently implemented and certified in `BOSS_HUNT_PURCHASE_JAVA.md`, with a separate two-round proof under `target/java-parity/boss-hunt-purchase-validation`. This does not extend the earlier proof to complete Fide confirmation, eligibility/task/Namek-war or generic reply-enqueue lifecycle.
