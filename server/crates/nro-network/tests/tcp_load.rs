use nro_network::{
    CipherState, FrameCodec, ServerConfig, SessionContext, SessionHandler, TcpGameServer,
};
use nro_protocol::{Command, Message};
use std::{
    collections::HashSet,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const CLIENTS: usize = 32;
const OPERATIONS: usize = 250;

struct EchoHandler;

impl SessionHandler for EchoHandler {
    fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
        vec![message]
    }
}

#[test]
fn bounded_tcp_load_has_no_encrypted_frame_loss() {
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = probe.local_addr().unwrap();
    drop(probe);
    let running = Arc::new(AtomicBool::new(true));
    let server_running = Arc::clone(&running);
    let server = thread::spawn(move || {
        TcpGameServer::new(
            ServerConfig {
                bind_addr: address,
                max_connections: CLIENTS,
                max_connections_per_ip: CLIENTS,
                max_payload: 1_024,
                read_timeout: Duration::from_secs(5),
                write_timeout: Duration::from_secs(5),
                frame_timeout: None,
                accept_poll_interval: Duration::from_millis(1),
                outbound_queue_capacity: 64,
                max_outbound_bytes_per_session: 2 * 1024 * 1024,
                io_worker_threads: 1,
                handler_worker_threads: 2,
                handler_queue_capacity: 128,
                max_connect_rate_per_ip: None,
                connect_rate_window: Duration::from_secs(10),
                max_packets_per_second: None,
                packet_flood_burst: None,
                trusted_proxies: HashSet::from([
                    IpAddr::V4(Ipv4Addr::LOCALHOST),
                    IpAddr::V6(Ipv6Addr::LOCALHOST),
                ]),
            },
            EchoHandler,
        )
        .run(&server_running)
        .unwrap();
    });

    let workers: Vec<_> = (0..CLIENTS)
        .map(|client| thread::spawn(move || run_client(address, client)))
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    running.store(false, Ordering::Release);
    server.join().unwrap();
}

#[test]
fn pipelined_tcp_load_drains_outbound_between_requests() {
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = probe.local_addr().unwrap();
    drop(probe);
    let running = Arc::new(AtomicBool::new(true));
    let server_running = Arc::clone(&running);
    let server = thread::spawn(move || {
        TcpGameServer::new(
            ServerConfig {
                bind_addr: address,
                max_connections: 1,
                max_connections_per_ip: 1,
                max_payload: 1_024,
                read_timeout: Duration::from_secs(5),
                write_timeout: Duration::from_secs(5),
                frame_timeout: None,
                accept_poll_interval: Duration::from_millis(1),
                outbound_queue_capacity: 4,
                max_outbound_bytes_per_session: 2 * 1024 * 1024,
                io_worker_threads: 1,
                handler_worker_threads: 1,
                handler_queue_capacity: 16,
                max_connect_rate_per_ip: None,
                connect_rate_window: Duration::from_secs(10),
                max_packets_per_second: None,
                packet_flood_burst: None,
                trusted_proxies: HashSet::from([
                    IpAddr::V4(Ipv4Addr::LOCALHOST),
                    IpAddr::V6(Ipv6Addr::LOCALHOST),
                ]),
            },
            EchoHandler,
        )
        .run(&server_running)
        .unwrap();
    });

    let result = run_pipelined_client(address, 128);
    running.store(false, Ordering::Release);
    server.join().unwrap();
    result.unwrap();
}

fn run_client(address: SocketAddr, client: usize) {
    let mut stream = connect_with_retry(address);
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(&[0xE5, 0, 0]).unwrap();
    let session_key = read_session_key(&mut stream);

    let codec = FrameCodec::new(1_024);
    let mut writer = CipherState::new(&session_key).unwrap();
    let mut reader = CipherState::new(&session_key).unwrap();
    for operation in 0..OPERATIONS {
        let payload = [
            u8::try_from(client).unwrap(),
            operation.to_be_bytes()[0],
            operation.to_be_bytes()[1],
        ];
        let message = Message::new(1, payload.to_vec());
        let wire = codec
            .encode_standard_encrypted(&message, &mut writer)
            .unwrap();
        stream.write_all(&wire).unwrap();
        assert_eq!(
            read_server_message(&mut stream, codec, &mut reader),
            message
        );
    }
}

fn run_pipelined_client(address: SocketAddr, operations: usize) -> std::io::Result<()> {
    let mut stream = connect_with_retry(address);
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.write_all(&[0xE5, 0, 0])?;
    let session_key = read_session_key(&mut stream);

    let codec = FrameCodec::new(1_024);
    let mut writer = CipherState::new(&session_key).unwrap();
    let mut reader = CipherState::new(&session_key).unwrap();
    let mut wire = Vec::with_capacity(operations.saturating_mul(6));
    let messages = (0..operations)
        .map(|operation| {
            Message::new(
                1,
                vec![operation.to_be_bytes()[0], operation.to_be_bytes()[1]],
            )
        })
        .collect::<Vec<_>>();
    for message in &messages {
        wire.extend_from_slice(
            &codec
                .encode_standard_encrypted(message, &mut writer)
                .unwrap(),
        );
    }
    stream.write_all(&wire)?;
    for expected in messages {
        assert_eq!(
            read_server_message(&mut stream, codec, &mut reader),
            expected
        );
    }
    Ok(())
}

fn read_session_key(stream: &mut TcpStream) -> Vec<u8> {
    let mut header = [0_u8; 3];
    stream.read_exact(&mut header).unwrap();
    assert_eq!(header[0], 0xE5);
    let payload_length = usize::from(u16::from_be_bytes([header[1], header[2]]));
    let mut payload = vec![0_u8; payload_length];
    stream.read_exact(&mut payload).unwrap();
    let key_length = usize::from(payload[0]);
    assert_eq!(payload.len(), key_length + 1);
    let mut key = payload[1..].to_vec();
    for index in 1..key.len() {
        key[index] ^= key[index - 1];
    }
    key
}

fn connect_with_retry(address: SocketAddr) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match TcpStream::connect(address) {
            Ok(stream) => return stream,
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(2)),
            Err(error) => panic!("failed to connect load client: {error}"),
        }
    }
}

fn read_server_message(
    stream: &mut TcpStream,
    codec: FrameCodec,
    cipher: &mut CipherState,
) -> Message {
    let mut command_wire = [0_u8; 1];
    stream.read_exact(&mut command_wire).unwrap();
    let mut probe = cipher.clone();
    let command = i8::from_be_bytes([probe.decrypt_read(command_wire[0])]);
    assert_eq!(
        Command(command).server_frame_length(),
        nro_protocol::FrameLength::Standard16
    );
    let mut length_wire = [0_u8; 2];
    stream.read_exact(&mut length_wire).unwrap();
    let payload_len = usize::from(u16::from_be_bytes([
        probe.decrypt_read(length_wire[0]),
        probe.decrypt_read(length_wire[1]),
    ]));
    let mut payload_wire = vec![0_u8; payload_len];
    stream.read_exact(&mut payload_wire).unwrap();
    let mut wire = Vec::with_capacity(payload_len + 3);
    wire.extend_from_slice(&command_wire);
    wire.extend_from_slice(&length_wire);
    wire.extend_from_slice(&payload_wire);
    codec.decode_server_encrypted(&wire, cipher).unwrap().0
}
