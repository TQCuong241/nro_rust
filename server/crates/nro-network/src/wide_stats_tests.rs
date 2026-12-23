use super::*;

fn sender_fixture() -> (
    SessionSender,
    mpsc::Receiver<OutboundBatch>,
    mpsc::SyncSender<()>,
) {
    let (sender, receiver) = mpsc::sync_channel(8);
    let (delivery, delivered) = mpsc::sync_channel(1);
    let session = SessionSender::new_for_test(
        sender,
        Arc::new(AtomicBool::new(true)),
        SessionWake::Thread(thread::current()),
        Arc::new(Mutex::new(delivered)),
    );
    (session, receiver, delivery)
}

fn stat_message() -> Message {
    let mut writer = nro_protocol::MessageWriter::new();
    writer.write_u8(5);
    writer.write_stat_i64(5_000_000_000);
    writer.into_message(-30)
}

#[test]
fn wide_economy_mixed_broadcast_preserves_each_recipients_capabilities_and_queue_size() {
    let mut writer = nro_protocol::MessageWriter::new();
    writer.write_i32(42);
    writer.write_stat_i64(2_000_000_000_000);
    writer.write_economy_i64(1_999_999_999_999);
    writer.write_u8(7);
    let message = writer.into_message(-30);
    for stats in [false, true] {
        for economy in [false, true] {
            let (sender, receiver, _) = sender_fixture();
            sender.clone().set_wide_stats(stats);
            sender.clone().set_wide_economy(economy);
            sender.send(message.clone()).unwrap();
            let mut batch = receiver.recv().unwrap();
            let expected_size = 13 + usize::from(stats) * 4 + usize::from(economy) * 4;
            assert_eq!(batch.byte_size, expected_size + 4);
            let (selected, _, _) = batch.next_message().unwrap();
            let mut reader = selected.reader();
            assert_eq!(reader.read_i32().unwrap(), 42);
            if stats {
                assert_eq!(reader.read_i64().unwrap(), 2_000_000_000_000);
            } else {
                assert_eq!(reader.read_i32().unwrap(), i32::MAX);
            }
            if economy {
                assert_eq!(reader.read_i64().unwrap(), 1_999_999_999_999);
            } else {
                assert_eq!(reader.read_i32().unwrap(), i32::MAX);
            }
            assert_eq!(reader.read_u8().unwrap(), 7);
            assert_eq!(reader.remaining(), 0);
        }
    }
}

#[test]
fn wide_economy_queue_quota_uses_expanded_money_not_legacy_length() {
    let (mut sender, _, _) = sender_fixture();
    sender.max_queued_bytes = 10;
    sender.set_wide_economy(true);
    let mut writer = nro_protocol::MessageWriter::new();
    writer.write_economy_i64(2_000_000_000_000);
    assert!(matches!(
        sender.send(writer.into_message(6)),
        Err(NetworkError::OutboundQueueFull)
    ));
    assert_eq!(sender.queued_bytes(), 0);
}

#[test]
fn wide_stats_broadcast_uses_each_recipients_own_negotiated_width() {
    let (legacy, legacy_receiver, _) = sender_fixture();
    let (wide, wide_receiver, _) = sender_fixture();
    wide.clone().set_wide_stats(true);
    let message = stat_message();
    legacy.send(message.clone()).unwrap();
    wide.send(message.clone()).unwrap();
    let (legacy_message, _, _) = legacy_receiver.recv().unwrap().next_message().unwrap();
    let (wide_message, _, _) = wide_receiver.recv().unwrap().next_message().unwrap();
    assert_eq!(legacy_message.payload.len(), 5);
    assert_eq!(
        legacy_message.reader().read_remaining(),
        message.payload.as_ref()
    );
    let mut reader = wide_message.reader();
    assert_eq!(reader.read_u8().unwrap(), 5);
    assert_eq!(reader.read_i64().unwrap(), 5_000_000_000);
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn wide_stats_response_batches_expand_stats_but_not_ids_or_resource_packets() {
    let (sender, receiver, _) = sender_fixture();
    sender.set_wide_stats(true);
    let plain = Message::new(1, vec![1, 2, 3]);
    sender
        .send_all(vec![stat_message(), plain.clone()])
        .unwrap();
    let mut batch = receiver.recv().unwrap();
    assert_eq!(batch.byte_size, 9 + 4 + 3 + 4);
    assert_eq!(batch.next_message().unwrap().0.payload.len(), 9);
    assert_eq!(batch.next_message().unwrap().0, plain);
    assert!(batch.next_message().is_none());
}

#[test]
fn wide_stats_queue_quota_counts_the_expanded_wire_payload() {
    let (mut sender, _, _) = sender_fixture();
    sender.max_queued_bytes = 9;
    sender.set_wide_stats(true);
    assert!(matches!(
        sender.send(stat_message()),
        Err(NetworkError::OutboundQueueFull)
    ));
    assert_eq!(sender.queued_bytes(), 0);
}

#[test]
fn wide_stats_wait_for_delivery_uses_the_same_negotiated_width() {
    let (sender, receiver, delivered) = sender_fixture();
    sender.set_wide_stats(true);
    let worker = thread::spawn(move || {
        let (message, wait, size) = receiver.recv().unwrap().next_message().unwrap();
        assert_eq!(message.payload.len(), 9);
        assert_eq!(size, 13);
        assert!(wait);
        delivered.send(()).unwrap();
    });
    sender.send_wait(stat_message()).unwrap();
    worker.join().unwrap();
}
