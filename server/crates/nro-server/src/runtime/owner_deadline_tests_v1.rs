use super::global_runtime_wait_duration;
use std::time::Duration;

#[test]
fn global_worker_wait_never_sleeps_past_an_owner_callback_deadline() {
    let cases = [
        (500, Some(7), 7),
        (500, Some(0), 0),
        (500, Some(1), 1),
        (500, Some(99), 99),
        (500, Some(100), 100),
        (500, Some(101), 100),
        (2, Some(7), 2),
        (7, Some(2), 2),
        (0, Some(7), 0),
        (0, None, 0),
        (1, None, 1),
        (99, None, 99),
        (500, None, 100),
    ];
    for (global_ms, owner_ms, expected_ms) in cases {
        assert_eq!(
            global_runtime_wait_duration(
                Duration::from_millis(global_ms),
                owner_ms.map(Duration::from_millis),
            ),
            Duration::from_millis(expected_ms),
            "global deadline {global_ms} ms, owner deadline {owner_ms:?} ms",
        );
    }
}
