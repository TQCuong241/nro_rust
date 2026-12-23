# Actual live owner charging scheduler

This comparison adds fresh-per-map actor activation to the retained stepped
owner-update matrix. It runs the production global worker, its actual dispatcher
and the owner deadline initialized by `start_owner_updates`. It does not call
owner updates directly, replace clocks or force due deadlines.

## Original Java observations

Two completed original runs compile all 559 unchanged Java sources against the
unchanged original library using JDK 17. Each executes actual `Player.start`,
inherited `Player.run`, full `Player.update` and Controller command -45.
The matrix contains 112 cases: seven real charging levels, visible/hidden pets,
map 0 and each home map 21/22/23, and requests 100/750 ms after startup.

Each case observes three natural callbacks. The first request phase completes
before the first callback; the second lies between callbacks one and two.
An ItemTime subclass records entry clocks and calls the original ItemTime update.
After callback three, the observer requires an actual Player.run/Functions.sleep
stack with no Player.update frame before disconnecting, interrupting and joining
the owned source thread. There are 224 independent completion witnesses across
the two accepted source runs. Initial inactive recovery/armor clocks are seeded
once as fixture inputs, not rewritten per callback.

Both raw source state/packet fixtures are byte-identical:
`762F27F86946E22B5F20B2C2FB5B68ACEF77B2C6DBB06852E64601EE6A11F60D`.
Each contains 336 callbacks, 602 packet deliveries and 84 owner task packets.
The earlier entry-only source observations are retained but are not used as
whole-update completion or teardown proof.

## Native behavioral red and fix

The unchanged native comparison uses encrypted incoming -45 and real network
queues for the owner, same-zone peer and outside-zone observer. FIFO/output
markers delimit observations without filtering game packets. Peers remain
unstarted, matching source component sessions. The global worker is stopped
and joined after the third deadline advance before state/packet capture.

The first immutable native run has 84 differences and 686 deliveries. All
differences are extra same-zone peer start-charge packets in home maps; owner
state/packets, ordinary-map fields and all clock witnesses match. Original
EffectSkillService routes charging through Service.sendMessAllPlayerInMap,
which sends only to the owner on offline maps. The native recharge publication
now checks actual catalog map type 1 before publishing to peers. Owner replies
are unchanged; the rule also applies to stop and observer recharge messages.

The post-fix run keeps the exact comparison and original fixture unchanged and
produces zero differences, 602 deliveries and 84 task packets over all 112 cases.
It uses fixed startup bounds 490..850 ms and subsequent periods 990..1200 ms,
with no behavioral retries, packet normalization or observation-window changes.
Evidence, rejected runs, snapshots and independent proofs are retained under
`target/java-parity/live-owner-scheduler-validation`.

## Scope still unproved

This is bounded natural charging cadence/publication parity, not equivalence of
every owner update branch. Active timed-item/fusion/effect/armor/pet ordering,
passive recovery/stamina, actor replacement and full login/shutdown/maintenance
lifecycle still require separate source oracles. Source recording sessions are
transport doubles, not the real socket constructor. Factory/JDBC/persistence and
the twelve existing ignored integration tests remain unproved. The earlier 88
original gates are historical until freshly rebound to the current stage.
