mod handler_session_tests {
    use super::*;

    struct ProbeHandler {
        ready: mpsc::SyncSender<SessionSender>,
        started: mpsc::SyncSender<()>,
        release: Mutex<mpsc::Receiver<()>>,
        handled: mpsc::Sender<Message>,
    }

    impl SessionHandler for ProbeHandler {
        fn ready(&self, _session: SessionContext, sender: SessionSender) {
            self.ready.send(sender).unwrap();
        }

        fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
            if message.command == 1 {
                self.started.send(()).unwrap();
                self.release
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
            }
            self.handled.send(message.clone()).unwrap();
            vec![message]
        }
    }

    struct LiveSession {
        client: TcpStream,
        outbound: SessionSender,
        writer: crate::CipherState,
        reader: crate::CipherState,
        handler: Option<HandlerHandle>,
        dispatcher: Option<HandlerDispatcher>,
        started: mpsc::Receiver<()>,
        release: mpsc::SyncSender<()>,
        handled: mpsc::Receiver<Message>,
        finished: mpsc::Receiver<Result<(), NetworkError>>,
        stop_runtime: Option<oneshot::Sender<()>>,
        session_thread: Option<thread::JoinHandle<()>>,
    }

    impl LiveSession {
        fn new(queue_capacity: usize) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let (ready, captured) = mpsc::sync_channel(1);
            let (started, entered) = mpsc::sync_channel(1);
            let (release, released) = mpsc::sync_channel(1);
            let (handled, observed) = mpsc::channel();
            let metrics = Arc::new(NetworkMetricsInternal::default());
            let dispatcher = HandlerDispatcher::new(
                Arc::new(ProbeHandler {
                    ready,
                    started,
                    release: Mutex::new(released),
                    handled,
                }),
                1,
                queue_capacity,
                Arc::clone(&metrics),
            )
            .unwrap();
            let handler = dispatcher.handle();
            let session_handler = handler.clone();
            let (finished, completion) = mpsc::sync_channel(1);
            let (stop_runtime, keep_runtime_alive) = oneshot::channel();
            let session_thread = thread::spawn(move || {
                let (stream, peer_addr) = listener.accept().unwrap();
                stream.set_nonblocking(true).unwrap();
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .unwrap();
                runtime.block_on(async {
                    let stream = AsyncTcpStream::from_std(stream).unwrap();
                    let (_shutdown_sender, shutdown) = watch::channel(false);
                    let context = SessionContext { id: 1, peer_addr };
                    let result = serve_async_session(
                        stream,
                        &test_config(address, Duration::from_secs(5)),
                        context,
                        &session_handler,
                        shutdown,
                        metrics,
                    )
                    .await;
                    session_handler.disconnected(context).await.unwrap();
                    let _ = finished.send(result);
                    let _ = keep_runtime_alive.await;
                });
            });
            let mut client = TcpStream::connect(address).unwrap();
            client.set_nodelay(true).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            client
                .set_write_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let key = complete_client_handshake(&mut client);
            let outbound = captured.recv_timeout(Duration::from_secs(3)).unwrap();
            Self {
                client,
                outbound,
                writer: crate::CipherState::new(&key).unwrap(),
                reader: crate::CipherState::new(&key).unwrap(),
                handler: Some(handler),
                dispatcher: Some(dispatcher),
                started: entered,
                release,
                handled: observed,
                finished: completion,
                stop_runtime: Some(stop_runtime),
                session_thread: Some(session_thread),
            }
        }

        fn handler(&self) -> &HandlerHandle {
            self.handler.as_ref().unwrap()
        }

        fn send(&mut self, message: &Message) {
            let frame = FrameCodec::new(1024)
                .encode_standard_encrypted(message, &mut self.writer)
                .unwrap();
            self.client.write_all(&frame).unwrap();
        }

        fn receive(&mut self) -> Message {
            read_encrypted_server_message(&mut self.client, FrameCodec::new(1024), &mut self.reader)
        }

        fn close(&self) {
            assert!(self.outbound.request_close());
            self.finished
                .recv_timeout(Duration::from_secs(3))
                .unwrap()
                .unwrap();
        }
    }

    impl Drop for LiveSession {
        fn drop(&mut self) {
            let _ = self.outbound.request_close();
            let _ = self.release.try_send(());
            if let Some(stop_runtime) = self.stop_runtime.take() {
                let _ = stop_runtime.send(());
            }
            if let Some(session_thread) = self.session_thread.take() {
                let _ = session_thread.join();
            }
            drop(self.handler.take());
            if let Some(dispatcher) = self.dispatcher.take() {
                let _ = dispatcher.join();
            }
        }
    }

    fn wait_until(mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !ready() {
            assert!(Instant::now() < deadline, "handler state did not advance");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn async_session_close_releases_pending_handler_admission() {
        let mut session = LiveSession::new(1);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let permit = runtime
            .block_on(Arc::clone(&session.handler().realtime.permits).acquire_owned())
            .unwrap();
        let references = Arc::strong_count(&session.handler().realtime.permits);
        session.send(&Message::new(42, vec![1]));
        wait_until(|| Arc::strong_count(&session.handler().realtime.permits) > references);
        session.close();
        let remaining = Arc::strong_count(&session.handler().realtime.permits);
        drop(permit);
        assert_eq!(
            remaining, references,
            "closed session left detached admission work"
        );
        assert!(session.handled.try_recv().is_err());
    }

    #[test]
    fn async_session_close_cancels_queued_request_before_worker_runs_it() {
        let mut session = LiveSession::new(4);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let context = SessionContext {
            id: 2,
            peer_addr: "127.0.0.1:12345".parse().unwrap(),
        };
        let first = runtime
            .block_on(
                session
                    .handler()
                    .start_handle(context, Message::new(1, vec![])),
            )
            .unwrap();
        session
            .started
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        session.send(&Message::new(42, vec![7]));
        wait_until(|| session.handler().realtime.permits.available_permits() == 2);
        session.outbound.send(Message::new(10, vec![9])).unwrap();
        assert_eq!(session.receive(), Message::new(10, vec![9]));
        session.close();
        let barrier = runtime
            .block_on(
                session
                    .handler()
                    .start_handle(context, Message::new(43, vec![])),
            )
            .unwrap();
        session.release.send(()).unwrap();
        runtime.block_on(handler_result(first)).unwrap();
        runtime.block_on(handler_result(barrier)).unwrap();
        let commands: Vec<_> = session
            .handled
            .try_iter()
            .map(|message| message.command)
            .collect();
        assert_eq!(
            commands,
            vec![1, 43],
            "closed session request still executed"
        );
    }

    #[test]
    fn async_session_preserves_pipelined_request_and_response_order() {
        let mut session = LiveSession::new(4);
        let expected: Vec<_> = (0..128_u16)
            .map(|sequence| Message::new(42, sequence.to_be_bytes().to_vec()))
            .collect();
        for message in &expected {
            session.send(message);
        }
        for message in &expected {
            assert_eq!(&session.receive(), message);
        }
        let handled: Vec<_> = session.handled.try_iter().collect();
        assert_eq!(handled, expected);
        session.close();
    }
}
