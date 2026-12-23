# Mabu owner, countdown and source-authorized World actions

This bounded stage follows the independently accepted 1259-test session-sidecar
baseline. That older result does not validate the new code. The global goal is
still active; this is not full Java gameplay, scheduler, database or DAO parity.

## Reproductions and evidence classification

`target/java-parity/mabu-owner-validation/mabu-owner-red.log` contains three
behavioral failures: an old home callback moved a same-ID successor, fresh UI
and descent consumed a previous allocation's cache, and an expired old timer
moved a successor. Fixtures retire the old World session, retain the Runtime
record and admit a distinct current allocation. Mabu event records are explicitly
seeded; these are not original admission or random progression tests.

`countdown-owner-focused.log` records two strict-boundary failures introduced
while replacing the old timer: Rust acted at exactly 3000 ms, whereas executed
Java requires greater than 3000 ms. `countdown-java-red.log` actually passed
because edits overlapped compilation; it is not a behavioral reproduction.
`ownership-first-check.log` and `countdown-first-check.log` contain compile
errors, not production defects.

`mabu-current-extended.log` failed because the initial Java matrix omitted the
intermediate countdown values; that is a fixture lookup error. The separate
sequence oracle supplies all ten real Java steps without changing the original
1008-row matrix. `mabu-current-extended-green.log`, despite its historical name,
contains a real ordering failure: the final flag-reset packet reached the TCP
client before the three-second notice. Original goHome sends the notice before
invoking map transfer. Runtime now enqueues countdown messages before return-home
side effects. No assertion or packet was skipped to make that test pass.

## Executed Java references

`mabu_home_java.tsv` freezes 1008 rows: three IDs (1, 42, 2147483649), three
genders, pending false/true, remaining 30/27/3/1/0/-1/Integer.MAX_VALUE, elapsed
0/2999/3000/3001 and old/current source. Two distinct Player references have the
same numeric ID; the other reference's state and packets must stay unchanged.

`mabu_home_sequence_java.tsv` adds 30 rows: one uninterrupted ten-step sequence
per gender, each on the same Java Player object. Its clock advances by 3001 ms;
remaining values are 30, 27, 24, 21, 18, 15, 12, 9, 6 and 3. The menu opens only
at 30, the last notice precedes the transfer invocation, and each destination
is gender + 21, automatic zone -1, x 250. The other same-ID actor remains untouched.

The generator extracts unchanged bodies of six methods and one field from six
original files: MajinBuuService.goHome; NpcService.createMenuConMeo and createMenu;
Service.sendThongBao; Player.sendMessage; Util.canDoWithTime; ConstNpc.CON_MEO.
Fresh javac/java compares both frozen fixtures and original source/member hashes.
Session, Message, Player construction/setters, IDMark, the deterministic clock
and map transfer recording are explicit adapters. Actual Java map transfer,
MajinBuuService.update, scheduler threads, DAO and the full Java server do not run.

Exact behavior includes strict elapsed > 3000 ms, one decrement per call rather
than catch-up, Java signed-int subtraction, NPC 5/menu -1/avatar 4390, UTF packet
bytes and notice order. Rust's 1008-row regression tests the countdown component;
the three full sequences use active Runtime sessions and encrypted TCP, followed
by real serialized World transfers to each home map at x 250. The final notice
is checked before transfer-side packets, not the entire Java map-arrival stream.

## Ownership fences

Mabu records bind both the actual actor/session owner and a fresh run identity.
UI, descent, return and tick reject non-current owners; held old run tokens
cannot clear or move same-actor reentries. Cache removal/reset is conditional
on the matching owner/run. Timer actions revalidate after taking the request
gate and use owner-checked final sends. Boss-hit/kill cache updates lock scheduled
state before sessions and reject mismatched cache owners, but their original
event-source provenance is not yet fully fenced.

World's PlayerAction envelope validates frozen source actor, SID, identity and
membership in the serialized World worker before mutation. Only five supported
same-source actions are admitted. Tests cover replacement/reused SID, returned
membership, foreign targets and unsupported commands. Spaceship preflight
captures authorization before static-data work and refreshes arrival ownership
before revival. This is not a global request or returned-reply fence.

Trade expiry also adopts Java's strict > 180000 ms boundary. The real trade API
and TCP regression preserves the trade at 179999/180000 ms, cancels at 180001 ms,
checks notice-before-close on both participants and verifies silent replay.

## Validation and remaining work

The stage verifier keeps one outer test worker and all existing internal
concurrency tests. The unchanged 50 ms E2E threshold is not relaxed. The previous
default-parallel timing failures remain unresolved and are not certified here.
Two independent final rounds, round-1 and round-2, both finish with 1269 passed,
zero failed and 12 ignored across 35 suites. All 21 gate exits are zero in each
round: workspace/doc tests, both Clippy scopes, skill probe, offline bootstrap,
11 generator tests, manifest/source inspection, whitespace and nine Java families.
Clippy stays at 21 existing diagnostic signatures with zero new diagnostics.

Each round freshly executes 5355 Java reference cases: 1038 Mabu, 48 trade,
12 session, 48 departure, 48 retirement, 54 presence, 16 fusion, 28 alias and
4063 boss (five modes). The eighteen Java build directories are distinct, both
Mabu fixtures match exactly, and its original source/member records match across
both rounds as well as before/after each run. The unchanged 1008-row fixture SHA
is 9FB0F8F01875CFC3BA016B5A506CC301602A515ACAB0FD1EEE438ABE931C6999; the new sequence
SHA is D42F1CE861DCF3BD4CCE85A140165259FAD91F3CBB0F2C0A8B6DF03A86B924E6.

The verifier fingerprints 386 discovered workspace Rust sources, Cargo manifests,
frozen TSV files and named reference scripts. All four before/after snapshots and
the current source inventory/hashes are identical. The aggregate acceptance
record is `target/java-parity/mabu-owner-validation/final-proof.json`;
`accepted=true` is bounded validation, while `goal_complete=false` is intentional.
After acceptance only this document and the journal receive result updates;
production code, tests and fixtures stay unchanged.

Still open: full Mabu update/admin exemption/random flag and points progression,
event/boss generation and source fencing, complete NPC context and Java map
arrival, generic reply lifetime and slow-I/O persistence windows, real DB/DAO,
performance/default-parallel stability, full companion/egg/hold/fusion/HTVV
behavior, and earlier F01/F05/F07/F11 work. Do not infer all-error or whole-Java
parity from this bounded stage.
