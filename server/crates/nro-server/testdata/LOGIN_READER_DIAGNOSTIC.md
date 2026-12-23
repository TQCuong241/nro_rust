# Historical login I/O 997 diagnostic

The training certification failure remains unaccepted: `test_deep_pet_damage_ordered_control` failed while waiting for an authenticated character/map with Windows I/O 997 after receiving command -74. Green reruns are not a root-cause repair.

The ignored, reproducible adapter in `target/java-parity/login-reader-validation` extracts the unchanged original connect/frame-reading functions and transparently delegates to the actual standard TCP socket. In particular, `read_exact` delegates to the standard socket's own implementation instead of changing its syscall path. Diagnostics retain requested byte counts, elapsed times, error kinds and raw OS codes without synthesizing errors or treating 997 as a timeout.

The bounded synthetic run passes 42 TCP cases: two cycles, command/length/payload fragmentation, and delays 90/99/100/101/110/200/410 ms. It sends genuinely encrypted -74 then -30 and checks full payloads and the cipher cursor. Ordinary timeouts actually report TimedOut/raw 10060; raw 997 is not reproduced.

A second adapter compiles the complete original E2E test source, with only a transparent socket type and an absolute module path. Eight source-member bodies are bound unchanged; nested tests are loaded from their original files. Libraries are selected by the completed original E2E Cargo dependency fingerprints, not file timestamps. The initial mismatched-library compilation failure is retained as setup evidence.

Two scheduled, single-worker rounds each execute all 29 original E2E tests: 29 passed, zero failed/ignored, including the historically failing test and fragmented-reader control. Round 1 logs 7367 socket operations and 308 raw-10060 timeouts; round 2 logs 7402 operations and 292 such timeouts. Neither logs 997. No failure is retried or discarded. All 1143 accepted-source/reference/diagnostic/link records are verified unchanged over this diagnostic interval. The summary SHA-256 is `FE5DAAA3133663195F099CA80B34E1161D94C82C7521907CE45720705B38B67A`.

Original blocking mode, 100 ms socket read timeout, 3 s in-frame deadline, 5 s outer wait, 50 ms world-tick threshold and internal concurrency remain unchanged. No production/native-test code, fixture or live server/database is changed by this diagnostic. Subsequent separately recorded peer-broadcaster changes do not retroactively turn these historical link/source snapshots into current-tree snapshots. The evidence narrows observed behavior but neither reproduces nor repairs 997; the full goal remains active.
