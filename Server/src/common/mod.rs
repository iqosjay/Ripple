pub(crate) mod clock;

pub(crate) fn valid_id(bytes: &[u8]) -> bool {
    bytes.len() == 16 && bytes[6] >> 4 == 4 && bytes[8] >> 6 == 2
}
