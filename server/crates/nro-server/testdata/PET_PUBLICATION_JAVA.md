# Pet event publication, actor ownership, and Java reference boundaries

This slice fixes the Rust asynchronous boundary between filtering/applying
a World reply and actually enqueuing its encoded messages. It does not
claim full Java concurrency, transport, login, or gameplay parity.

## Reproduced failures

Three regressions fail against the previous publication path using real
localhost TCP connections: an already accepted old-child hit is sent after
replacement; older HP is sent after newer HP has been applied; and two
accepted copies publish the same hit twice. The original red log remains
under `target/java-parity/pet-publication-validation`.

HP application already rechecked actor identity, but the encoder/sender
still used the earlier reply independently. A correct saved snapshot alone
did not prevent a negative-ID packet from affecting a new same-ID child.

## Final validation and queueing

`dispatch_encoded_world_response` now holds the session-state lock and
outbound-registry read lock through final validation, encoding, and
SessionSender.send_all_reliable. That operation uses nonblocking quota
reservation/try-send; this lock scope does not await a socket write or
execute another World command. Actor binding, recipient relocation, and
session registry changes cannot interleave between this validation and
the queue insertion.

Joined, Left, and BossPetDamaged are checked against their exact source
actor, owner session, source zone, event sequence, and source-presence
transition. A per-response cohort preserves multiple valid hits and
transitions in their input order, rather than replacing every response
with only its final hit. If a newer state arrives outside that cohort,
older damage is suppressed; a still-valid late initializer refreshes HP,
including the ordinary Java death sidecar. Valid same-response HP
transitions are not all rewritten to the final HP.

Publication watermarks belong to each receiving session and source child,
not one global owner-only flag. HP and explicit presence markers remain
separate, so an excluded owner can still receive its previously unsent
copy while the observer's duplicate is suppressed. New actor/session
ownership resets those watermarks. Recipients are rechecked against their
current area. Metadata is committed only after successful queue insertion;
it is neither a TCP acknowledgement nor a promise that a remote client
rendered the packet. Queue rejection closes the slow sender without
recording the failed delivery or dirtying the saved player.

These maps are ephemeral ActivePlayerSession state, not PlayerSnapshot or
DAO data. Dirty/persisted area changes clear them; successful commits prune
entries whose owner is no longer indexed as active. This limits retained
source identities to the active owner set rather than every historical
visitor. A cleared-map replay with no area change is not yet fully tracked.

## Executed Java and inspected source

The existing Java references are regenerated and freshly compiled for each
gate: 54 ordinary presence packet rows, 16 retained-fusion rows, 28 alias
rows, and 4063 boss rows. All original full-file/member fingerprints remain
checked. The single-update encoder delegates the same original packet
logic used by the response encoder; the 54-row differential also compares
the new entry point with the complete response and direct initializer.
See `../../nro-services/testdata/PET_PRESENCE_JAVA.md` and
`../../nro-world/testdata/PET_FUSION_JAVA.md` for executed/adapted boundaries.

An additional record fingerprints eleven inspected methods from seven
original Java files, explicitly marking all eleven as **not executed** by
that record: both Service.sendMessAllPlayerInMap overloads, MapService's
offline classification, ChangeMapService.exitMap, Zone list access/removal,
Player send/isPl/dispose, Pet.dispose, and PetService's normal replacement.
The Player-based sender refuses a null player/zone; normal exit sends -6
and clears the zone; replacement exits/disposes the old object before
creating its successor. Offline exit differs and does not itself clear
the zone. The raw Zone-based sender has no actor-identity guard, so these
methods must not be presented as proof of our Java concurrent queueing.

## Coverage and open scope

There are ten added runtime regressions and eleven TCP tests in the shared
packet fixture module, including the pre-existing 54-row/252-frame corpus.
Tests cover partial/excluded recipients, two simultaneous publishers,
eight races between publication and actual replacement, a same-actor
return, a recipient moving area, late dead initialization, multiple hits
followed by departure, and actual byte-quota rejection. Replacement traces
permit an old-damage prefix before the new initializer or no old damage,
never old damage after the successor. World sync contexts provide real
source stamps; the test hit amounts are routing adapters, not Java RNG.
Noop ready capture supplies real SessionSenders; these fixtures do not
execute application login or a Java network server.

From this workspace on the current machine, run:

```powershell
pwsh -NoProfile -File target/java-parity/pet-publication-validation/VERIFY_RUST.ps1
```

The guard applies to the context-stamped World publication path. Direct
map-arrival/presence streams do not yet share a complete known-entity
ledger, and an early hit can still precede the recipient's initializer.
Successful replacement retirement now has a bounded explicit receipt and
normal/offline departure differential, documented in
`PET_RETIREMENT_JAVA.md`. The separate World-issued terminal departure
authorization, actual logout/HTVV packet ordering and guarded owner
sidecar transaction are documented in `PET_DEPARTURE_JAVA.md`. These
cover loss of the current actor binding, not every outgoing stream or
stale logout command race.
Legacy non-boss HP/MP, attack/progression/movement/effect events still lack
complete source context. Full initializer appearance/max-HP/flag freshness,
offline/map113 geometry, full fusion stats, dead revival, DAO/DB, and
broader multi-client gameplay remain open. The user's goal and
F01/F05/F07/F11 are not declared complete by this slice.
