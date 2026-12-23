# Ordinary normal-shop purchase: executed original Java

## Scope and source

The ordinary inventory-item path executes unchanged original `ShopService.buyItem`,
`takeItem`, ordinary payment, opened-shop copying, item creation, incremental-option
delivery, ordered stacking, authoritative bag sorting, notices and final money writers.
The harness also includes the original expansion/bean guards and special-item predicate;
their special branches are not certified by these ordinary profiles.

`target/java-parity/ordinary-purchase-validation/GENERATE.ps1` extracts 53 source/member
or adapter-contract records from 16 original files. The Java source tree is never edited.
Storage, session/client version and singleton setup are explicit adapters. Unmodeled
special-token, world pickup, charm, egg, spaceship, HP/MP and bean-stat branches throw.

Actual JSON data binds shop 1 / NPC 7 / normal type 0 / tag BUNMA / tab 1, the first
offer's new flag, and templates 220, 457, 869 and 1705. Prices, options, wallets and
imported bag layouts are explicitly synthetic profiles. Coupon is real existing state
and is checked independently; the money packet contains gold, gems and ruby only.
Power requirements use the original integer field and JDBC assignment contracts.
Tab display uses the original ShopDAO `replaceAll("<>", "\n")` assignment contract.

## Frozen executed output

Both client versions 213 and 214 run every profile:

| Fixture | Cases | SHA-256 |
| --- | ---: | --- |
| ordinary_purchase_dao_java.tsv | 7680 | EF33876E05ACF87AB56CECD899517DF654829BA1126312F477D21BFBAFB059D1 |
| ordinary_capacity_dao_java.tsv | 2880 | BF46AF3F50FC881BE1D31305ADAE14B1E166F57FAEF3DF8ADB977660555C3077 |
| ordinary_options_dao_java.tsv | 1920 | 5BE4B9B20722E93A0E65A4BBB202F65EE8083D0930B5ABCC837D0C399FE5B8E2 |
| ordinary_cached_dao_java.tsv | 2560 | 36FC5CCD3A1B17AFE6ED2E52BB8B12EDDDDFB5C35A6E056634C22748FF840545 |

The 15040 rows compare all four wallets, complete opening/purchase packets, held offer
price/options, and authoritative bag positions/quantities/options. Capacity profiles
include 0, 1, 127, 128, 255, 256, 257, 511, 512 and 513. Signed option parameters,
incremental overflow, ordered-option mismatches, type-14 option bypass, nonstackable
items, 999/100-million boundaries and repeated cached-view purchases are included.
Paid wallets/prices in this matrix are nonnegative and at most Java `int` maximum.

The first data adapter incorrectly passed the raw tab separator. Its fixtures and
source/data records remain recoverable in `rejected-raw-tab-binding`; the diagnostic
opening-packet log is retained. Corrected fixtures are newly executed Java output with
new names, not manually patched expected bytes. Publication interruptions also retain
their logs and exact-prefix-only resume checks.

## Native correction and validation

The corrected path uses the owned deep opened view, revalidates owner/Arc/map/shop under
the session lock, checks signed-byte empty count before payment, removes options
249/76/39, defaults empty options to 73, and implements original incremental and stack
rules. Shared ordinary/BHM delivery mutates the actual bag using first-empty/last-occupied
swaps and moves imported slot timestamps with the item. Compact wire encodes that actual
state, not a serializer-only rearrangement. Complete reply preparation precedes commit;
failure preserves state and still appends the original final money message.

Four encrypted native matrix tests consume all 15040 rows. Additional native controls
cover stale/replaced/retired/rebound owners, imported timestamp identity and preparation
failure rollback under an oversized native option-label fault. This fault control is
not a Java paid-failure oracle. New creation-clock equality with Java is not claimed.

Two full unchanged-tree rounds are accepted: each has 1361 passed, zero failed,
12 existing ignored tests, 35 suites and 29 zero-exit gates. Runtime has 427 unit tests;
Domain 48, Persistence 117 and World 325 plus its integration test remain required.
Each round freshly compiles all 17 Java reference families / 35124 cases; the rounds
use 34 distinct compiled directories. Four snapshots and the final discovered inventory
match all 464 Rust/Cargo/TSV/named-script hashes. Clippy stays 21 baseline / 21 current /
zero new diagnostics. `final-proof.json` records accepted scope and `goal_complete=false`.
Existing internal concurrency and the original 50 ms E2E requirement remain unchanged;
one outer worker and `--test-threads=1` are used. No application server or live database
is started. Corrected-oracle legacy-route red evidence and exact route restoration are
retained; all 15040 legacy-route cases fail before the correction and pass afterward.

## Remaining goal

This is not complete generic/special shop, Controller admission, negative paid-money,
live-DB/DAO, all inventory callers, final enqueue/race, world reward or whole-server
parity certification. Expansion, charms, beans, hairstyles and listed ID-specific/world
special routes are not migrated here. Other normal inventory templates and currency
delivery kinds are not certified by these four item IDs. A data-only inspection finds
six currency templates but no shop offers for them in the bound JSON snapshot; this is
not currency-delivery parity evidence. Whole global-shop removal remains a next oracle
scope even though offer removal and held cost/options mutations are covered here.
The full user goal remains active.
