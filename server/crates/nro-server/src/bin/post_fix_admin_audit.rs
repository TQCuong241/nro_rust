#[test]
fn post_fix_audit_admin_rejections_emit_filterable_events() {
    let root = std::env::temp_dir().join(format!("nro-admin-log-audit-{}-{}", std::process::id(), unix_nanos()));
    fs::create_dir_all(&root).unwrap();
    let log_path = nro_server::logging::init_from_env().unwrap();
    let before = fs::metadata(&log_path).unwrap().len();
    let mut rejected = 0;
    for _ in 0..12 {
        let response = run_header_only_request(
            "GET /api/accounts HTTP/1.1\r\nAuthorization: Bearer audit-wrong-token\r\n\r\n",
            test_state(&root),
        );
        if response.starts_with("HTTP/1.1 401 Unauthorized") {
            rejected += 1;
        }
    }
    nro_server::logging::flush().unwrap();
    let after = fs::metadata(&log_path).unwrap().len();
    eprintln!("admin TCP: unauthorized_responses={rejected}/12, log_bytes_before={before}, log_bytes_after={after}");
    assert_eq!(rejected, 12);
    assert!(after > before, "actual HTTP authentication failures produce no event for the configured Fail2ban filter");
}
