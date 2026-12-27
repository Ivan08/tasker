use super::*;

use super::{
    diag::parse_diag,
    procfs::{proc_addr, proc_row},
    reader::opens,
};
#[test]
#[cfg(target_endian = "little")]
fn opens_parser_handles_unknown_fields_and_missing_records() {
    assert_eq!(
        opens("Tcp: Foo PassiveOpens ActiveOpens\nTcp: 1 4 5"),
        Some((5, 4))
    );
    assert_eq!(opens("Tcp: Foo ActiveOpens\nTcp: 1 4"), None);
    assert_eq!(opens(""), None);
}
#[test]
#[cfg(target_endian = "little")]
fn kernel_addresses_and_unconnected_udp() {
    let c = proc_row(
        "1: 0100007F:1F90 00000000:0000 07 00000001:00000002 00:0 00 1000 0 124 1",
        Protocol::Udp,
    )
    .unwrap();
    assert_eq!(c.id.local, "127.0.0.1:8080".parse().unwrap());
    assert_eq!(c.id.inode, 124);
    assert_eq!(c.queues, [2, 1]);
    assert_eq!(c.state, SocketState::UNCONNECTED);
    assert_eq!(
        proc_addr("00000000000000000000000001000000:01BB").unwrap(),
        "[::1]:443".parse().unwrap()
    );
    assert_eq!(
        proc_addr("0000000000000000FFFF00000100007F:0000").unwrap(),
        "[::ffff:127.0.0.1]:0".parse().unwrap()
    );
    assert!(c.disconnect().is_err());
}
#[test]
fn short_bad_data_and_counter_lengths() {
    assert!(proc_addr("✈11111:0101").is_none());
    assert!(parse_diag(&[0; 71], Protocol::Tcp).is_none());
    let mut row = [0u8; 284];
    row[0] = libc::AF_INET as u8;
    row[1] = 1;
    row[4..6].copy_from_slice(&8080u16.to_be_bytes());
    row[8..12].copy_from_slice(&[127, 0, 0, 1]);
    row[72..74].copy_from_slice(&212u16.to_ne_bytes());
    row[74..76].copy_from_slice(&2u16.to_ne_bytes());
    row[204..212].copy_from_slice(&567u64.to_ne_bytes());
    row[276..284].copy_from_slice(&123u64.to_ne_bytes());
    let conn = parse_diag(&row, Protocol::Tcp).unwrap();
    assert_eq!(conn.id.local, "127.0.0.1:8080".parse().unwrap());
    assert_eq!(conn.bytes, Some([567, 123]));
    assert!(
        parse_diag(&row[..139], Protocol::Tcp)
            .unwrap()
            .bytes
            .is_none()
    );
}

#[test]
fn state_numbers_and_unknown_values() {
    assert_eq!(SocketState::UNCONNECTED.label(), "UNCONN");
    assert_eq!(SocketState::ESTABLISHED.label(), "ESTABLISHED");
    assert_eq!(SocketState::LISTEN.label(), "LISTEN");
    assert_eq!(SocketState(13).label(), "BOUND");
    assert_eq!(SocketState(u8::MAX).label(), "UNKNOWN");
}
