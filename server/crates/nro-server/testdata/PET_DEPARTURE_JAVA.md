# Terminal disciple departure: executed Java and publication boundaries

This follow-up handles genuine World departures after Runtime has removed
the current disciple binding, including owner logout and admitted HTVV.
It is not complete known-entity, all outgoing-stream or full-gameplay parity.

## Source authorization and enqueue transaction

World mints an opaque shared `PetDepartureAuthorization` only after stamping
an actual PetLeft. It seals the exact actor allocation, owner session,
master/negative disciple IDs, source zone and event/presence sequence.
Runtime cannot construct one. Joined, status, state and damage contexts do
not inherit it. Equality compares receipt identity rather than mutable
delivery history.

Final publication permits that sealed terminal Left only when the owner
is no longer indexed, or the same owner session has neither a saved pet
nor a current pet actor. A later replacement or relogin, including a new
owner session without a pet, invalidates the exception. Replacement
receipts and ordinary current-actor guards remain separate and unchanged.

The receipt carries per-recipient successful queue-publication records,
shared across reply clones. They are committed only after reliable batch
enqueue succeeds, not on filtering, encoding or a failed byte quota.
They survive removal of the owner's ordinary delivery-watermark entry.
They are reply-lifetime state, not permanent global visitor tombstones
and not TCP acknowledgments.

For live owner HTVV, chat/effect, World control/departure and potential/
have-pet sidecars use one reliable batch under the existing session and
outbound locks. Prefix/suffix authentication selects the newest eligible
actual departure, rechecking the owner's session, source area and existing
recipient delivery watermark. An older skipped Left cannot authorize
sidecars on replay. Offline owner sidecars record the logical departure
and watermark after enqueue even though no -6 is sent. Late rebinding
rejects both the destructive departure and stale owner sidecars.

## Executed original Java

The reference extracts 26 original members from 14 Java source files,
without rewriting method bodies. Nineteen original methods, the exact
HTVV switch branch, and four fields execute. NON_FUSION and Message's
writeLong body are extracted but not executed in the selected readInt
path. Fresh runs compare all member and LF-normalized full-file SHA256
fingerprints before and after execution.

Executed methods include both Client.remove overloads, Pet.dispose,
Pet.fusionEffect, ChangeMapService.exitMap, both map broadcast helpers,
map classification, Zone.getPlayers/removePlayer, Player.sendMessage/isPl,
Service.addSMTN/sendHavePet, PlayerService.sendTNSM, NPoint.tiemNangUp,
Util.maxIntValue and original Message int/Ngojc writers.

The frozen `crates/nro-services/testdata/pet_departure_java.tsv` has 48
observations: HTVV versus disconnect, normal map5 versus offline map21,
three negative IDs (including int32 overflow), and pet powers 0, 5000,
2147483648 and 4294967297. Services checks all 48 owner/observer byte
streams and HTVV's full-width canonical potential gain. Runtime TCP
tests independently exercise actual logout and admitted HTVV commands.

Normal logout sends owner -6 before disciple -6 to observers; the leaving
owner receives neither. Normal HTVV sends effect125 before disciple -6,
then positive potential -3 and have-pet -107 to the owner. Owner status
chat44 precedes the admitted branch and is covered by Runtime, not this
Java reference. Offline HTVV sends only owner effect, optional potential
and have-pet; observers receive nothing and no -6 is sent. Power0 sends
no potential increment packet.

Java casts the long potential amount to int before Util.maxIntValue:
2147483648 becomes INT_MIN and 4294967297 becomes 1 on the wire. Rust
now uses the same low-32-bit conversion, without truncating persisted
potential. Ordinary pet IDs and effect IDs preserve Java int32 casts.

## Adapters and explicit non-claims

Only the admitted HTVV case branch is extracted from Pet.update, not its
full health/effect/clock/admission behavior or worker thread. The wrapper
supplies a Namek owner, a positive power-limit provider and owner power0.
Unused powerUp and calSubTNSM adapters throw if accidentally reached.
Map fixtures, transport capture, superclass Player.dispose, DAO and
disconnect are offline adapters. The superclass adapter recurses into
the original Pet.dispose but is not the original Player.dispose body.
Account database work is disabled through joinedGame=false; inactive
clan/trade/dragon/rank/effect dependencies are supplied by adapters.

The Java offline HTVV branch retains the detached object's zone pointer
because exitMap returns early. The fixture records this (old_zone_null
false); Rust's canonical no-pet cleanup does not reproduce that dangling
Java object. This is a packet/lifecycle admission comparison, not a
claim of identical disposed heap graphs or live database behavior.

## Evidence and remaining work

Evidence is under `target/java-parity/pet-departure-validation`.
`java-order-red.log` preserves the Java-correct ordering failures and
`java-order-green.log` confirms the original two corrected cases.
Earlier exploratory terminal probes assumed the reverse order; they are
retained but are not Java-order parity proof. `potential-wire-red.log`
captures saturation versus Java wraparound; the first attempted green
also records a corrected test assumption about the offline zone pointer.
`potential-wire-second-green.log` passes all 48 final frozen rows.
`owner-prefix-replay-second-red.log` reproduces stale auxiliary replay;
its first attempt failed to compile because of a test-helper name.
`terminal-departure-final-focused.log` passes 27 publication tests,
including terminal receipts, replay, relogin, quota and offline HTVV.

Full independent Rust/Java validation rounds are recorded separately;
only a round whose complete exit list is zero is accepted. Prior
pet-retirement validation evidence is not overwritten.

Two independent complete rounds are accepted: each has 1224 passed,
zero failed and 12 ignored
across 35 suites; World has 297 unit plus one integration test, Runtime
has 324 library tests, and Services has 274 passing plus four ignored
tests. All 18 gate exit codes are zero, with 21 previous/current Clippy
diagnostics and no new warnings. Fresh departure48, retirement48,
presence54, fusion16, alias28 and boss4063 Java observations match;
source/member hashes and Rust source snapshots remain unchanged.
Evidence lives in separate `round-1` and `round-2` directories. Rust
sources and fixtures do not change between those accepted runs. The
subsequent source-session command and index-key follow-up has separate
validation in `SESSION_RETIREMENT_JAVA.md`.

Direct map-arrival and raw returned initializers still need a common
known-entity ledger (damage-before-initializer and same-area clear replay).
Observer HTVV effect publication is still separate from the final
departure fence. No-sender raw reply fallback is not the live enqueue
transaction. Source-session World departure and old-index cleanup now
have bounded follow-up evidence in `SESSION_RETIREMENT_JAVA.md`, not a
proof of full login/logout sidecar or persistence ownership. Full Java
HTVV admission/timing,
initializer max-HP/appearance/flags, other progression/effect/movement
streams, full fusion statistics, map113 geometry and DAO/DB parity remain
open. No multi-client performance stress benchmark is claimed.
