# Ordinary fusion against executed full-original Java

`ordinary_fusion_java.tsv` contains 288 calls through actual
`Controller.onMessage` command -108 and actual `Pet.changeStatus(FUSION)`.
Each oracle freshly compiles all 559 original Java sources plus the unchanged
original library JAR. Two independent accepted runs produce SHA-256
`F5263712A61F0032CEF226B116AAE2A805AA7F597EBEEAF5F3DB8B92D03B9A66`.
Original Java, catalogs and SQL are not changed or rewritten.

## Actual coverage

Twelve disciple types, three genders, initial fusion modes 0/4/6/8 and
living/dead disciples execute real Controller, Pet, NPoint, Service,
ItemTimeService and Map/Zone constructors/detach. Body capacity is thirteen
empty slots and bag capacity is eight empty slots. Source map0 and caption
metadata are loaded. The socket transport alone is recorded, using an
allocated session whose socket constructor never runs; client version is 231.
No stats or packet sequences are reconstructed or precomputed.

The native test calls the real RuntimeHandler command -108 and world worker;
owner/peer packets use SessionSender, handshake, encrypted TCP and the real
frame codec. It compares every command, count, payload and order, all owner/
disciple point-vital fields, fusion/status, presence, empty bag and whether
the unfusion time changes. Source last-fusion timestamp-change truth is
compared to newly scheduled native fusion presence, not an absolute clock
or a timer-expiry observation.

The complete native red measures 324 packet-field mismatches: all 288 owner
sequences and 36 peer sequences. Point/vital and status fields already match.
The bounded green measures zero mismatches over 684 packets. No fields are
normalized in this fixture, and no spawn-X RNG comparison is involved.

## Corrections

Source rejection notices for already-fused and dead disciples are retained.
Private disciple chat and the 600-second item-time packet precede departure.
Fusion effect, aura and appearance precede the owner point packet; peers
receive the source HP-observer packet after appearance. Previously aura and
peer HP were missing and the remaining packets arrived in the wrong order.

The shared owner-prefix helper retains player-publication authorization
before reliable enqueue. Porata's earlier point-before-join use stays intact;
ordinary fusion now uses the same authorization for chat/time before exit.
The first new Java setup round had an incorrect runner self-manifest path;
it stops before compiling or measuring and is preserved as rejected. Accepted
original rounds are numbered 2/3, not that setup round.

## Remaining limits

The original owned JVM exits only after measurements, output and offline
safety assertions complete. No real account, external network, JDBC, factory
execution, source mutation or external process launch is used. Source geometry
is 1x1 and does not exercise mobs, NPCs, waypoints or movement physics.

This does not execute `Fusion.update` or prove timer expiry/cooldown boundaries,
going-home races, missing-disciple requests, clothing/Gogeta bomb preparation,
food/charm/card/monkey interactions, combat/healing, delayed publication or
live database behavior. Historical full round `porata-sparse-full-source-1`
passes 1,429 tests before this newer source and is not its acceptance evidence.
New full-round manifests are authoritative. The overall goal remains incomplete;
bounded equality is not proof of whole-server Java parity.
