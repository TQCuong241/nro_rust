use nro_data::GameCatalog;
use nro_network::{
    CipherState, FrameCodec, ServerConfig, SessionContext, SessionHandler, SessionSender,
    TcpGameServer,
};
use nro_protocol::{Command, FrameLength, Message, MessageWriter};
use nro_server::DEFAULT_SERVER_NAME;
use nro_services::{
    ClientRequest, decode_request, encode_data_update, encode_item_updates, encode_login_bootstrap,
    encode_map_template, encode_map_update, encode_mob_template, encode_resource_version,
    encode_server_list, encode_skill_update,
};
use std::{
    collections::HashSet,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

struct BootstrapHandler {
    catalog: GameCatalog,
    data_directory: PathBuf,
    advertised_addr: SocketAddr,
}

impl SessionHandler for BootstrapHandler {
    fn handle(&self, _session: SessionContext, message: Message) -> Vec<Message> {
        match decode_request(message).unwrap() {
            ClientRequest::ClientProfile(_) => {
                vec![
                    encode_server_list(
                        DEFAULT_SERVER_NAME,
                        &self.advertised_addr.ip().to_string(),
                        self.advertised_addr.port(),
                    )
                    .unwrap(),
                ]
            }
            ClientRequest::Login { .. } => {
                encode_login_bootstrap(&self.catalog, &self.data_directory).unwrap()
            }
            ClientRequest::DataUpdate => {
                vec![encode_data_update(&self.data_directory).unwrap()]
            }
            ClientRequest::MapUpdate => vec![encode_map_update(&self.catalog).unwrap()],
            ClientRequest::SkillUpdate => vec![encode_skill_update(&self.catalog).unwrap()],
            ClientRequest::ItemUpdate => encode_item_updates(&self.catalog).unwrap(),
            ClientRequest::MapTemplate { map_id } => {
                vec![encode_map_template(&self.data_directory, map_id).unwrap()]
            }
            ClientRequest::MobTemplate { mob_id } => {
                vec![encode_mob_template(&self.data_directory, 2, mob_id).unwrap()]
            }
            _ => Vec::new(),
        }
    }

    fn ready(&self, _session: SessionContext, sender: SessionSender) {
        sender.send(encode_resource_version()).unwrap();
    }
}

#[test]
#[ignore = "requires external binary asset pack"]
fn synthetic_v231_client_receives_ordered_encrypted_bootstrap_and_updates() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest.join("../..");
    let data_directory = workspace.join("data");
    let catalog = GameCatalog::from_nosql_dir(&data_directory).unwrap();
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = probe.local_addr().unwrap();
    drop(probe);

    let handler = BootstrapHandler {
        catalog,
        data_directory,
        advertised_addr: address,
    };
    let running = Arc::new(AtomicBool::new(true));
    let server_running = Arc::clone(&running);
    let server = thread::spawn(move || {
        TcpGameServer::new(
            ServerConfig {
                bind_addr: address,
                max_connections: 4,
                max_connections_per_ip: 4,
                max_payload: 16 * 1024 * 1024,
                read_timeout: Duration::from_secs(2),
                write_timeout: Duration::from_secs(2),
                frame_timeout: None,
                accept_poll_interval: Duration::from_millis(2),
                outbound_queue_capacity: 32,
                max_outbound_bytes_per_session: 2 * 1024 * 1024,
                io_worker_threads: 1,
                handler_worker_threads: 2,
                handler_queue_capacity: 64,
                max_connect_rate_per_ip: None,
                connect_rate_window: Duration::from_secs(10),
                max_packets_per_second: None,
                packet_flood_burst: None,
                trusted_proxies: HashSet::from([
                    IpAddr::V4(Ipv4Addr::LOCALHOST),
                    IpAddr::V6(Ipv6Addr::LOCALHOST),
                ]),
            },
            handler,
        )
        .run(&server_running)
        .unwrap();
    });

    let mut client = connect_with_retry(address);
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    client.write_all(&[0xE5, 0, 0]).unwrap();
    let mut key_frame = [0_u8; 28];
    client.read_exact(&mut key_frame).unwrap();
    assert_eq!(&key_frame[..3], &[0xE5, 0, 25]);
    assert_eq!(key_frame[3], 24);
    let mut session_key = key_frame[4..].to_vec();
    for index in 1..session_key.len() {
        session_key[index] ^= session_key[index - 1];
    }

    let codec = FrameCodec::new(16 * 1024 * 1024);
    let mut client_write_cipher = CipherState::new(&session_key).unwrap();
    let mut server_read_cipher = CipherState::new(&session_key).unwrap();
    assert_eq!(
        read_server_message(&mut client, codec, &mut server_read_cipher).command,
        -74
    );

    let mut profile = MessageWriter::new();
    profile.write_i8(2);
    profile.write_i8(4);
    profile.write_i8(2);
    profile.write_bool(false);
    profile.write_i32(1280);
    profile.write_i32(720);
    profile.write_bool(true);
    profile.write_bool(false);
    profile.write_utf("PC|2.3.1").unwrap();
    write_client_message(
        &mut client,
        codec,
        &mut client_write_cipher,
        &profile.into_message(-29),
    );
    assert_eq!(
        read_server_message(&mut client, codec, &mut server_read_cipher).command,
        -29
    );

    let mut login = MessageWriter::new();
    login.write_i8(0);
    login.write_utf("test").unwrap();
    login.write_utf("1234").unwrap();
    write_client_message(
        &mut client,
        codec,
        &mut client_write_cipher,
        &login.into_message(-29),
    );
    let commands: Vec<_> = (0..5)
        .map(|_| read_server_message(&mut client, codec, &mut server_read_cipher).command)
        .collect();
    assert_eq!(commands, [-77, -93, -28, -31, -82]);

    for (request, expected) in [
        (Message::new(-87, Vec::new()), vec![-87]),
        (Message::new(-28, vec![6]), vec![-28]),
        (Message::new(-28, vec![7]), vec![-28]),
        (Message::new(-28, vec![8]), vec![-28, -28, -28, -28]),
        (Message::new(-28, vec![10, 0]), vec![-28]),
        (Message::new(11, vec![0]), vec![11]),
    ] {
        write_client_message(&mut client, codec, &mut client_write_cipher, &request);
        let actual: Vec<_> = (0..expected.len())
            .map(|_| read_server_message(&mut client, codec, &mut server_read_cipher).command)
            .collect();
        assert_eq!(actual, expected);
    }

    drop(client);
    running.store(false, Ordering::Release);
    server.join().unwrap();
}

fn connect_with_retry(address: SocketAddr) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match TcpStream::connect(address) {
            Ok(stream) => return stream,
            Err(error) if Instant::now() < deadline => {
                let _ = error;
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("failed to connect synthetic client: {error}"),
        }
    }
}

fn write_client_message(
    stream: &mut TcpStream,
    codec: FrameCodec,
    cipher: &mut CipherState,
    message: &Message,
) {
    let wire = codec.encode_standard_encrypted(message, cipher).unwrap();
    stream.write_all(&wire).unwrap();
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
    let header_len = match Command(command).server_frame_length() {
        FrameLength::Standard16 => 2,
        FrameLength::Extended24 => 3,
    };
    let mut length_wire = vec![0_u8; header_len];
    stream.read_exact(&mut length_wire).unwrap();
    let payload_len = match Command(command).server_frame_length() {
        FrameLength::Standard16 => usize::from(u16::from_be_bytes([
            probe.decrypt_read(length_wire[0]),
            probe.decrypt_read(length_wire[1]),
        ])),
        FrameLength::Extended24 => {
            let low = usize::from(probe.decrypt_read(length_wire[0].wrapping_add(128)));
            let middle = usize::from(probe.decrypt_read(length_wire[1].wrapping_add(128)));
            let high = usize::from(probe.decrypt_read(length_wire[2].wrapping_add(128)));
            low | (middle << 8) | (high << 16)
        }
    };
    let mut payload_wire = vec![0_u8; payload_len];
    stream.read_exact(&mut payload_wire).unwrap();
    let mut wire = Vec::with_capacity(1 + header_len + payload_len);
    wire.extend_from_slice(&command_wire);
    wire.extend_from_slice(&length_wire);
    wire.extend_from_slice(&payload_wire);
    codec.decode_server_encrypted(&wire, cipher).unwrap().0
}
