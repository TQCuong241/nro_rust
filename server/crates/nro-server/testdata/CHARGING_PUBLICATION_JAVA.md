# Original Java charging publication versus the actual native runtime

The runtime test consumes the two unchanged charging fixtures published under
`nro-services/testdata`. Their provenance is the complete original Java source
execution described in `CHARGING_SEQUENCE_JAVA.md`, not an arithmetic rewrite.

The bounded test runs the real runtime recharge scheduler entry point, native
point getters, native service, world command validation, recipient registry,
packet encoders, network queue, frame encoder and encryption. Three connected
clients independently decrypt the owner, same-zone peer and other-zone output.
FIFO barrier packets delimit each observation; they are test instrumentation,
not game packets or a substitute for the production charge messages.

Coverage is seven actual skill levels, visible/hidden pet inputs, four vital
inputs and active/count-nine initial charging states: 112 scenarios, 1,344
observations and 1,232 explicitly timed native scheduler invocations. Derived
vitals, healing and outgoing messages are computed by native code; expected
Java outputs are never imported into the native actor or service state.

Every native game packet is compared without filtering, in recipient order.
The original projection compares HP/MP subcommands 5/6, observer HP subcommand
14, chat command 44 and charging-stop command -45. Original command 43 belongs
to the surrounding full owner/pet updater, is counted explicitly, and remains
in the unchanged raw fixture. Excluding it defines the isolated charging
publication contract; this is not proof of complete owner updater parity.

The test also compares native HP, MP, maximum HP/MP and active charging state.
It expects no charge packets at the other-zone client. It does not establish
persisted Java stop/reset counts, inactive/dead/stunned/count-ten inputs,
initial skill dispatch, live clock cadence, high-vital overflow behavior,
passive recovery, full owner/pet phase ordering or all earlier Java gates.

Each validation round freezes native sources, fixtures, the runtime catalog,
the complete original source inventory and reference evidence before running,
and independently rehashes the inputs afterwards. A green round requires the
unchanged comparison test from a preserved pre-fix behavior-red run, and an
independent raw-state/packet projection with zero differences.

The pre-fix `charging-runtime-publication-red-4` run completed all observations
and independently reproduced 466 recipient-trace differences: 156 owner
traces missing charging chat and 310 peer traces missing observer HP updates.
The native runtime delivered 1,000 charge packets versus the source's 1,466.
All five compared state fields and all other-zone traces already matched.
The surrounding original updater's 1,232 command-43 deliveries are retained
in the original raw trace, not claimed as native charging publication.

Three setup rejections remain preserved: a binary target selecting zero
runtime tests, an invalid capture-formatter field access, and an invalid
temporary creation name. None is counted as a reproduced behavior failure.
