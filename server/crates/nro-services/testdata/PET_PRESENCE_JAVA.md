# Pet presence packets against executed original Java members

The frozen `pet_presence_java.tsv` contains 54 packet observations from the
main Java tree at `src_nro/src`, compiled and
executed offline with JDK 17.0.12. It is an ordinary pet-presence packet
oracle, not a full Java server, client, map-thread, or DAO oracle.

## Executed source and adapters

The generator extracts ten original members from six files without
rewriting their bodies: Zone.infoPlayer; Service.flagIconId,
Service.sendFlagPlayerToMe, Service.name; cn.readInt; Util.maxIntValue;
Player.isDie; and Message.writeInt, writeLong, writeLongByNgojc.
Full-file and member SHA-256 fingerprints are recorded separately.
Each verification regenerates the reference, compiles it into a fresh
directory, compares every row with the frozen fixture, and verifies that
the original source fingerprints remain unchanged.

The player-field providers, receiver/session holder, caption level, and
head/body/leg/mount/aura/front-effect/hat/ship getters are offline adapters.
The receiver captures Message bytes instead of using a Java socket.
DataOutputStream performs the original infoPlayer writes, including
modified UTF-8. Clan, boss, copy, mount, ship, monkey, follow cosmetics,
and other non-ordinary-pet appearance branches are not exercised.
No original Java source, real account, database, or running game server
is changed or contacted.

## Matrix and packet contract

The matrix is three names (`$pet`, Vietnamese text with a supplementary
dragon character, and an embedded NUL), three genders (0/1/2), three HP
values (0/80/2147483648), and two flags (0/11). Pet ID is -42; level is 7;
parts are 285/286/287; PK type is 1; position is (160, 200).
Maximum HP is max(100, HP). Numeric HP writes saturate through the
original Java Util.maxIntValue and cn.readInt path.

Every ordinary-pet initializer emits -5 followed by the -103 flag icon,
including flag zero. HP <= 0 additionally emits -8 afterward. This
infoPlayer death payload uses an int32 entity ID, unlike the separate
short-ID death-observer packet used in other Java service paths.

`pet_presence_and_sidecars_match_54_executed_java_packet_rows` compares
all commands, bytes, recipient sets, and order for both the WorldEvent
encoder and the direct WorldPet initializer. Runtime uses the complete
initializer consistently for the owner's arrival, visible pets, and
presence broadcast; it does not add an extra flag icon on those paths.

The two-recipient localhost regression exercises the real
RuntimeHandler.dispatch_targeted grouping, SessionSender reliable queues,
network writer, handshake, and encrypted TCP frame codec. Both clients
receive all 126 fixture packets in row order, for 252 decoded frames;
the test also rejects unexpected extra packets. Its input events are
encoding fixtures: it does not execute a Java network server or pass the
fixtures through runtime actor filtering, player login, or client rendering.

## Independent lifecycle regressions

World stamps each pet event with its original actor identity, owner
session, source zone, event sequence, and a source-presence transition.
Joined and Left establish new presence sequences. Status, state
observations, and real boss hits inherit that presence rather than
treating every HP update as another join.

Runtime keeps source presence separate from explicit arrival of a
join/leave reply, and keeps HP, MP, and status freshness independent.
Tests retain a delayed join after a newer hit in the same presence,
refresh its initializer HP instead of restoring stale HP100, reject
old joins/leaves after a genuine return of the same actor, handle
hit-before-join batches including death, and prevent an old status
reply from undoing fusion. Status ownership is rechecked during apply,
including when fusion occurs after filtering. World tests separately
exercise actual transitions, hidden fusion observations, real boss ticks,
replacement session rebinding, and departed-owner registry cleanup.

The 28-row alias/subHP oracle remains separate. Its pure reference
mutations use state-only observations at the Java mutation point after
the lifecycle adapter, not fictitious old-presence boss attacks.
Actual retained fusion is covered by the 16-row fusion oracle; the
boss selection/attack references cover 4063 rows in five fixtures.

## Reproduction and remaining scope

From this workspace on the current machine, run:

```powershell
pwsh -NoProfile -File target/java-parity/pet-presence-validation/VERIFY_RUST.ps1
```

The gate runs the workspace and doc tests, affected-crate and domain
Clippy, the skill audit, offline bootstrap check, parser/manifest checks,
whitespace check, baseline diagnostic comparison, and freshly compiled
presence/fusion/alias/boss Java references. Logs and source fingerprints
stay under `target/java-parity/pet-presence-validation`.

The source-presence guards and TCP fixture test do not prove atomic
actor validation through enqueue, per-recipient known-entity ordering,
or replacement departure delivery across every concurrent outbound
stream. Early damage may still precede the recipient's first initializer.
Legacy non-boss pet injury, skill MP, progression, movement, effects,
full fusion stats/calPoint, dead-pet revival, map geometry, special
costumes, live DAO/DB, and broader multi-client gameplay remain outside
this oracle. F01/F05/F07/F11 and the user's overall goal are not
declared closed by this packet/lifecycle slice.

The subsequent context-stamped World publication guard is documented in
`../../nro-server/testdata/PET_PUBLICATION_JAVA.md`. It adds final
ownership/area validation through queue insertion and per-recipient
deduplication without changing these packet bytes. The 54 rows now also
exercise `encode_targeted_world_update`. Direct initializer streams and
the complete known-entity ledger still require further work. Successful
replacement retirement and ordinary offline departure suppression have
separate executed evidence in
`../../nro-server/testdata/PET_RETIREMENT_JAVA.md`. Terminal departure
authorization and actual logout/admitted-HTVV ordering have subsequent
executed evidence in `../../nro-server/testdata/PET_DEPARTURE_JAVA.md`.
The common known-entity ledger, full admission/timing and stale logout
command races remain open.
