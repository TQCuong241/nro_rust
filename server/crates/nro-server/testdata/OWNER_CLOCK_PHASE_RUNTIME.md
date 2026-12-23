# Owner point-recovery clock phases

The original `player.NPoint.update` uses separate wall-clock reads for ordinary
healing and stamina. Healing is due strictly after 30,000 milliseconds. It sends
observer HP and owner HP/MP before stamping its recovery clock. Stamina is then
checked strictly after 60,000 milliseconds, incremented, and stamped before its
owner packet. Dead owners consume the due healing clock without restoring HP/MP.
Full stamina does not consume its clock. Home-map and managed-owner admission
remain unchanged.

The runtime samples its real clock inside these phases, not the earlier owner
callback timestamp. The authoritative world recovery operation is used once per
due component. Synthetic clock injection is available only in unit-test builds.

Original-source evidence is preserved in
`target/java-parity/owner-clock-phase-validation`. `original-owner-clock-1` invokes
the original full `Player.update` and records four callbacks and 19 deliveries.
`original-npoint-clock-1` invokes the original `NPoint.update` and records four
callbacks and 15 deliveries. Both use unchanged original classes and recording
sessions, not the real Java socket/factory/JDBC path. Their raw point, clock and
publication TSV files are copied unchanged into this directory.

The preserved `native-owner-clock-red-1` physically crosses the recovery deadlines
before the point phase. The native test uses actual wall time and the actual owner
callback, comparing all 14 deliveries for its three selected original cases. It
does not reproduce the recording-session delay during health publication.

The four-case NPoint timeline test replays source-recorded phase-entry and healing
stamp times with synthetic unit clock inputs. It drains real encrypted native
streams at each clock read, proving health packets precede the healing stamp and
stamina packets follow their stamp. It compares every packet, all final vitals,
and both final clocks. This is unit timeline evidence, not natural scheduler or
socket-backpressure equivalence. Strict-boundary and rejected-owner assertions
are retained; the versioned test adapter changes only their clock-input API.

Executed versions and rejected rounds are retained. No packet normalization,
packet dropping, widened deadlines, lint allowances, or source-oracle edits are
used. Whole-owner phase parity and the broader Java-fidelity goal remain open.
