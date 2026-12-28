use super::{Decoder, Encoder, Wire};
use std::io::ErrorKind;

fn encode(value: u64, bits: u32, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut out = Encoder::new(limit, 3);
    if bits == 32 {
        out.varuint(u32::try_from(value).unwrap())?;
    } else {
        out.varulong(value)?;
    }
    Ok(out.finish())
}

fn decode(input: &mut Decoder<'_>, bits: u32) -> std::io::Result<u64> {
    if bits == 32 {
        input.varuint().map(u64::from)
    } else {
        input.varulong()
    }
}

#[test]
fn boundaries_are_minimal_and_writes_respect_the_limit() {
    for bits in [32, 64] {
        let max = u64::MAX >> (64 - bits);
        let mut values = vec![0, 1, max];
        for shift in (7..bits).step_by(7) {
            let boundary = 1u64 << shift;
            values.extend([boundary - 1, boundary, boundary + 1]);
        }
        for value in values {
            let size = (64 - value.leading_zeros()).max(1).div_ceil(7) as usize;
            let bytes = encode(value, bits, size).unwrap();
            assert_eq!(bytes.len(), size);
            assert_eq!(
                encode(value, bits, size - 1).unwrap_err().kind(),
                ErrorKind::InvalidInput
            );
            let mut input = Decoder::new(&bytes, 3);
            assert_eq!(decode(&mut input, bits).unwrap(), value);
            assert_eq!(input.remaining(), 0);
            for cut in 0..size {
                assert!(decode(&mut Decoder::new(&bytes[..cut], 3), bits).is_err());
            }
        }
    }
    assert_eq!(encode(150, 32, 2).unwrap(), [0x96, 1]);
    assert_eq!(
        encode(u32::MAX.into(), 32, 5).unwrap(),
        [255, 255, 255, 255, 15]
    );
    assert_eq!(
        encode(u64::MAX, 64, 10).unwrap(),
        [255, 255, 255, 255, 255, 255, 255, 255, 255, 1]
    );
    assert_eq!(150u32.encode_to_vec().unwrap(), [150, 0, 0, 0]);
    assert_eq!(150u64.encode_to_vec().unwrap(), [150, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn rejects_redundant_groups_and_overflow_before_the_next_field() {
    for (bits, groups, overflow) in [(32, 5, 16), (64, 10, 2)] {
        for length in 2..=groups {
            for first in [0x80, 0x81] {
                let mut bytes = vec![0x80; length];
                bytes[0] = first;
                bytes[length - 1] = 0;
                assert!(decode(&mut Decoder::new(&bytes, 3), bits).is_err());
            }
        }
        for last in [overflow, 0x7f, 0x80, 0xff] {
            let mut bytes = vec![0xff; groups - 1];
            bytes.extend([last, 56]);
            let mut input = Decoder::new(&bytes, 3);
            assert!(decode(&mut input, bits).is_err());
            assert_eq!(input.varuint().unwrap(), 56);
        }
    }
}

#[test]
fn variable_integers_do_not_change_byte_string_padding() {
    for size in [0, 2, 253, 254] {
        let data = vec![7u8; size];
        let text = String::from("涟音🌊");
        let mut out = Encoder::new(1024, 3);
        out.varuint(150).unwrap();
        out.varulong(56).unwrap();
        data.write(&mut out).unwrap();
        text.write(&mut out).unwrap();
        1234u64.write(&mut out).unwrap();
        let bytes = out.finish();
        assert_eq!(bytes.len() % 4, 3);
        assert_eq!(&bytes[..3], &[0x96, 1, 56]);
        let mut input = Decoder::new(&bytes, 3);
        assert_eq!(input.varuint().unwrap(), 150);
        assert_eq!(input.varulong().unwrap(), 56);
        assert_eq!(Vec::<u8>::read(&mut input).unwrap(), data);
        assert_eq!(String::read(&mut input).unwrap(), text);
        assert_eq!(u64::read(&mut input).unwrap(), 1234);
        assert_eq!(input.remaining(), 0);
    }
}
