mod post_fix_audit {
    use super::*;

    #[test]
    fn post_fix_audit_live_quota_must_survive_registry_pressure() {
        let config = ServerConfig {
            max_connections: 16,
            max_connections_per_ip: 16,
            max_connect_rate_per_ip: Some(3),
            connect_rate_window: Duration::from_secs(60),
            trusted_proxies: HashSet::new(),
            ..ServerConfig::default()
        };
        let registry = Arc::new(ConnectionRegistry::from_config(&config));
        let now = Instant::now();
        {
            let mut state = registry.state.lock().unwrap();
            for index in 0..MAX_TRACKED_ATTEMPT_IPS {
                let address = IpAddr::V6(std::net::Ipv6Addr::from((0x20010db8_u128 << 96) + index as u128));
                state.connect_attempts.insert(address, VecDeque::from([now]));
            }
        }
        let admitted = registry.acquire("198.51.100.254".parse().unwrap()).unwrap();
        let victim = {
            let mut state = registry.state.lock().unwrap();
            assert_eq!(state.connect_attempts.len(), MAX_TRACKED_ATTEMPT_IPS + 1);
            let victim = *state.connect_attempts.keys().next().unwrap();
            state.connect_attempts.insert(victim, VecDeque::from([now, now, now]));
            victim
        };
        let retry = registry.acquire(victim);
        eprintln!("registry pressure: selected_ip={victim}, unexpired_attempts_before=3, configured_limit=3, retry_admitted={}, tracked_after={}", retry.is_ok(), registry.state.lock().unwrap().connect_attempts.len());
        drop(admitted);
        assert!(matches!(retry, Err(NetworkError::RateLimitExceeded)), "arbitrary eviction deletes a live quota and re-admits the limited source");
    }

    #[test]
    fn post_fix_audit_unpressured_quota_control() {
        let config = ServerConfig { max_connect_rate_per_ip: Some(3), trusted_proxies: HashSet::new(), ..ServerConfig::default() };
        let registry = Arc::new(ConnectionRegistry::from_config(&config));
        let source = "198.51.100.8".parse().unwrap();
        for _ in 0..3 {
            drop(registry.acquire(source).unwrap());
        }
        assert!(matches!(registry.acquire(source), Err(NetworkError::RateLimitExceeded)));
    }

    struct PeerRecorder(mpsc::Sender<IpAddr>);

    impl SessionHandler for PeerRecorder {
        fn ready(&self, session: SessionContext, _sender: SessionSender) {
            self.0.send(session.peer_addr.ip()).unwrap();
        }

        fn handle(&self, _session: SessionContext, _message: Message) -> Vec<Message> {
            Vec::new()
        }
    }

    #[test]
    fn post_fix_audit_proxy_must_preserve_distinct_authentication_sources() {
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let backend_address = probe.local_addr().unwrap();
        drop(probe);
        let config = test_config(backend_address, Duration::from_secs(3));
        let (peer_sender, peer_receiver) = mpsc::channel();
        let running = Arc::new(AtomicBool::new(true));
        let server_running = Arc::clone(&running);
        let server = thread::spawn(move || TcpGameServer::new(config, PeerRecorder(peer_sender)).run(&server_running));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_address = listener.local_addr().unwrap();
        let proxy = thread::spawn(move || {
            let mut original_sources = Vec::new();
            for _ in 0..2 {
                let (mut client, source) = listener.accept().unwrap();
                original_sources.push(source.ip());
                client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut backend = connect_with_retry(backend_address);
                backend.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let proxy_header = format!(
                    "PROXY TCP4 {} 127.0.0.1 {} {}\r\n",
                    source.ip(),
                    source.port(),
                    backend_address.port()
                );
                backend.write_all(proxy_header.as_bytes()).unwrap();
                let mut request = [0_u8; 3];
                client.read_exact(&mut request).unwrap();
                backend.write_all(&request).unwrap();
                let mut header = [0_u8; 3];
                backend.read_exact(&mut header).unwrap();
                let mut payload = vec![0_u8; usize::from(u16::from_be_bytes([header[1], header[2]]))];
                backend.read_exact(&mut payload).unwrap();
                client.write_all(&header).unwrap();
                client.write_all(&payload).unwrap();
                let recorded = peer_receiver.recv_timeout(Duration::from_secs(2)).unwrap();
                original_sources.push(recorded);
            }
            original_sources
        });
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        for octet in [2, 3] {
            let mut client = runtime.block_on(async {
                let socket = tokio::net::TcpSocket::new_v4().unwrap();
                socket.bind(SocketAddr::from((Ipv4Addr::new(127, 0, 0, octet), 0))).unwrap();
                socket.connect(proxy_address).await.unwrap().into_std().unwrap()
            });
            client.set_nonblocking(false).unwrap();
            client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            complete_client_handshake(&mut client);
        }
        let sources = proxy.join().unwrap();
        running.store(false, Ordering::Release);
        server.join().unwrap().unwrap();
        eprintln!("proxy identity: frontend1={}, backend1={}, frontend2={}, backend2={}", sources[0], sources[1], sources[2], sources[3]);
        assert_eq!(sources[0], sources[1], "frontend source is replaced by the exempt proxy address before authentication");
        assert_eq!(sources[2], sources[3]);
    }
}
