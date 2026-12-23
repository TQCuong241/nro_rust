# Porata controllers against executed full-original Java

The three frozen fixtures are observations, not reconstructed Java methods.
Each oracle compiles all 559 original Java sources and the original library JAR
into a fresh directory. Original sources, catalogs and the SQL export remain
unchanged. No real account, live database, socket session constructor, external
network, process launch or source mutation is used.

## Actual controller and wire coverage

`porata_controller_java.tsv` contains 576 calls to the actual public
`UseItem.doItem`, covering 12 disciple types, three genders, earrings 454/921,
initial fusion modes 0/4/6/8, and living/dead disciples. Actual `Pet.fusion`,
`fusion2`, `unFusion`, NPoint, Service, Map/Zone constructors, actor detach/join,
source item/map/caption metadata and source random draws execute unchanged.
The socket transport alone is replaced by a recording session. Its constructor
does not run; client version is 231. Stats are not precomputed and templates
are not padded. Two independent accepted Java runs produce the same bytes:
SHA-256 `3CE1456000E4F14B4D15B9F27AC94185D5536DBC60C4DB1770A00BBD09F4BEB9`.

The native test calls the real RuntimeHandler and world worker. Owner and peer
messages pass through SessionSender, handshake, encrypted TCP and the real
frame codec. It checks every command, count, payload and order, all eight
recorded point/vital fields, fusion/status, actor presence, the retained item,
and whether the unfusion timestamp changes. Only the two-byte stochastic
spawn X field is normalized: 288 fields in this matrix. Both source/native
positions must stay within master X +/-10; RNG sequence identity is unproved.
All other bytes remain exact. The first complete native red measured 2,616
field mismatches; after state/order corrections 720 packet mismatches remained;
the accepted bounded green measures zero mismatches over 4,968 packets.

## Guard and bag coverage

`porata_guards_java.tsv` contains 144 additional public doItem calls: 12
profiles, three genders, both earrings and slot/template selectors. Missing
disciples, below/exact/above source power requirements, living/dead cooldown
checks, mode4 refusal, mode6/8 unfusion during cooldown, empty bags and negative
slots are executed. Cooldown input is 500ms since the preceding unfusion;
absolute clock values and boundary races are not compared. An initial native
red records 12 extra empty-slot notices; the bounded green has zero mismatches
over 756 packets. Its 48 stochastic X fields use the same explicit limit.
SHA-256 `08511DAC5234350F9EC41D67C823B74ECB65C629D9C0F115E9AF1E1E9CD7D9D6`.

`porata_bag_order_java.tsv` separately executes actual
`InventoryService.sortItems` for 16 sparse/full/empty layouts at capacities 4/8.
Source last-occupied-to-first-hole movement differs from stable compaction in
eight cases. The native test checks logical slots, template/options and reverses
Vec storage on alternating cases; occupied native timestamp metadata follows
the moved items. Java timestamp values are not compared. This is a real sort
oracle, not an additional public-controller oracle.
SHA-256 `396A346DE4350CD562CC0F938DD8A214EE68DBC64D90FC2ECC794AAAF2F8CE23`.

## Scope and lifecycle limits

The original TransactionService thread runs unchanged throughout controller
measurements. It is observed in the stack inventory. Only after complete
measurements, output and offline-safety assertions does the guard permit the
main thread to tear down its owned JVM. The timed-out earlier lifecycle run is
preserved as rejected, not counted as acceptance. The pure sort oracle needs
no controller worker teardown.

Source map0 metadata is bound, but its supplied geometry is 1x1 and has no
mobs, NPCs or waypoints. Actual map physics, factory/JDBC execution, other
fusion modes, clothing/timer/card/food/charm/monkey controller interactions,
overflow, combat/healing effects, cooldown boundary races and delayed publication
remain unproved. Public-controller sparse-bag coverage and its point-cache
correction are documented separately in `PORATA_SPARSE_JAVA.md`. Ordinary
pet presence still defaults to transport -1; Porata restoration explicitly
retains source transport 0. Existing ordinary-presence adapter fixtures are
unchanged. The overall goal remains incomplete until these broader gaps are
addressed; neither fixture equality nor a workspace pass proves whole-server
Java parity.
