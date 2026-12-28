use rl_runtime::Wire;
use std::collections::BTreeMap;

rl_runtime::record! {
    #[derive(Debug,PartialEq,Eq)]
    struct Record {
        active: bool,
        id: i64,
        name: Option<String>,
        data: Vec<u8>,
        counters: Vec<u32>,
    }
}

#[test]
fn golden_bytes_include_presence_and_utf8_byte_lengths() {
    let record = Record {
        active: true,
        id: -2,
        name: Some("音".into()),
        data: vec![0, 255],
        counters: vec![257],
    };
    let bytes = &[
        181, 117, 114, 153, 254, 255, 255, 255, 255, 255, 255, 255, 181, 117, 114, 153, 3, 233,
        159, 179, 2, 0, 255, 0, 21, 196, 181, 28, 1, 0, 0, 0, 1, 1, 0, 0,
    ];
    assert_eq!(&record.encode_to_vec().unwrap(), bytes);
    assert_eq!(Record::decode(bytes).unwrap(), record);
    for length in 0..bytes.len() {
        assert!(Record::decode(&bytes[..length]).is_err());
    }
    assert!(record.encode_bounded(bytes.len() - 1).is_err());
    assert_eq!(record.encode_bounded(bytes.len()).unwrap(), bytes);
    let mut trailing = bytes.to_vec();
    trailing.push(0);
    assert!(Record::decode(&trailing).is_err());
}

#[test]
fn invalid_and_oversized_data_fail_before_allocation() {
    assert!(bool::decode(b"\x02").is_err());
    assert!(Option::<bool>::decode(b"\xff").is_err());
    assert!(String::decode(b"\x01\0\0\0\xff").is_err());
    assert!(Vec::<u8>::decode(b"\xff\xff\xff\xff").is_err());
    assert!(Vec::<u64>::decode(b"\0\0\x04\0").is_err());
    assert!(Vec::<String>::decode(b"\xff\xff\xff\xff").is_err());
    assert!(bool::decode(b"\0").is_err());
}

#[test]
fn omitted_empty_and_false_are_distinct() {
    assert_ne!(
        None::<String>.encode_to_vec().unwrap(),
        Some(String::new()).encode_to_vec().unwrap()
    );
    assert_ne!(
        None::<bool>.encode_to_vec().unwrap(),
        Some(false).encode_to_vec().unwrap()
    );
    assert_ne!(
        None::<Vec<u8>>.encode_to_vec().unwrap(),
        Some(Vec::<u8>::new()).encode_to_vec().unwrap()
    );
}

#[test]
fn maps_are_deterministic_and_reject_noncanonical_input() {
    type Map = BTreeMap<i32, bool>;
    let entries = Map::from([(4, true), (1, false)]);
    let mut bytes = entries.encode_to_vec().unwrap();
    assert_eq!(Map::decode(&bytes).unwrap(), entries);
    bytes[16] = 1;
    assert!(Map::decode(&bytes).is_err());
    bytes[16] = 0;
    assert!(Map::decode(&bytes).is_err());
}

#[test]
fn short_and_long_lengths_are_canonical_and_aligned() {
    for length in [0, 1, 2, 3, 4, 252, 253, 254, 255, 256, 65536] {
        let data = vec![17u8; length];
        let bytes = data.encode_to_vec().unwrap();
        assert_eq!(bytes[0], length.min(254) as u8);
        assert_eq!(bytes.len() % 4, 0);
        assert_eq!(Vec::<u8>::decode(&bytes).unwrap(), data);
    }
    for bad in [[254, 0, 0, 0], [255, 0, 0, 0], [1, 2, 3, 0], [1, 255, 0, 0]] {
        assert!(String::decode(&bad).is_err());
    }
}
