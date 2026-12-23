use nro_network::{CipherState, FrameCodec, SessionIo};
use nro_protocol::{Message, MessageWriter};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc,
    thread,
    time::Duration,
};

#[test]
fn socket_handshake_then_encrypted_login_uses_transmitted_key() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, receiver) = mpsc::sync_channel(1);

    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut session = SessionIo::new(stream, 1024);
        assert_eq!(
            session.read_client_message().unwrap(),
            Message::new(-27, vec![])
        );
        session.complete_handshake().unwrap();
        sender.send(session.read_client_message().unwrap()).unwrap();
    });

    let mut client = TcpStream::connect(address).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    client.write_all(&[0xE5, 0x00, 0x00]).unwrap();

    let session_key = read_session_key(&mut client);
    assert_eq!(session_key.len(), 24);

    let mut payload = MessageWriter::new();
    payload.write_i8(0);
    payload.write_utf("test").unwrap();
    payload.write_utf("1234").unwrap();
    let login = payload.into_message(-29);
    let mut cipher = CipherState::new(&session_key).unwrap();
    let wire = FrameCodec::new(1024)
        .encode_standard_encrypted(&login, &mut cipher)
        .unwrap();
    client.write_all(&wire).unwrap();

    assert_eq!(
        receiver.recv_timeout(Duration::from_secs(2)).unwrap(),
        login
    );
    server.join().unwrap();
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
