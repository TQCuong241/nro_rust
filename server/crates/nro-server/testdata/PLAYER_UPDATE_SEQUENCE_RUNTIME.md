# Runtime owner update and home-map sequence

The unchanged full-packet comparison goes through encrypted incoming TCP -45,
the real decoder, RuntimeHandler, actual world state and actual runtime dispatch.
Owner, same-zone peer and other-zone observer receive encrypted output through
the real network queues. Incoming FIFO and outgoing queue markers delimit
observations. The comparison retains command 43 and compares twelve state,
cooldown and ordered raw-packet fields with no behavioral mismatch retries.

The immutable behavioral red has 28070 differences over 672 scenarios and
10920 observations. The production fix then produces zero differences and
exactly 12096 deliveries. The comparison file is unchanged between behavioral
red and green; the earlier setup rejections and snapshots are retained.

The global dispatcher now advances charging on the owner's update phase instead
of an independent skill-start timer. Active sessions start their owner deadline
500 ms after successful login initialization and advance it by 1000 ms per due callback without a
catch-up burst. Home maps consume the deadline but skip the charging and task
phases. Ordinary maps send the current task count and direction after charging,
using the existing task encoder and actual current task state.

The matrix explicitly seeds due deadlines to exercise each source-style update.
The additional deadline regression checks activation timing, no early or
duplicate advance, idempotent startup and the independent charging phase in all four maps. Neither
test is a live Java Player.run/global-worker cadence measurement. Other owner
pipeline branches, timed-item/fusion/pet ordering, lifecycle shutdown, factory,
JDBC and the twelve previously ignored integration tests remain separate work.

Constructing or activating an actor alone does not start its owner updater.
Java starts Player.run at the end of Controller.sendInfo; the native auth callers
start the deadline after successful login/character initialization. This keeps
component-only reference sessions from receiving unrelated task callbacks.
The earlier full-workspace rejection exposed eleven extra peer command-43
observations in the unchanged fusion-timer comparisons; its result and complete
logs are retained. No legacy assertion or observation window is changed.
