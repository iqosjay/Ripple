//! Reject oversized frames and malformed JPEG headers before publishing an avatar.
//! The client must still decode within its own limits. This does not validate entropy data.
use ripple_wire::pb::ErrorCode;

pub(crate) const MAX_AVATAR_BYTES: u64 = 1024 * 1024;
const MAX_SIDE: u16 = 2048;

pub(crate) fn validate(bytes: &[u8]) -> Result<(), ErrorCode> {
    if bytes.len() as u64 > MAX_AVATAR_BYTES {
        return Err(ErrorCode::FileTooLarge);
    }
    let mut data = bytes
        .strip_prefix(&[0xff, 0xd8])
        .and_then(|slice| slice.strip_suffix(&[0xff, 0xd9]))
        .ok_or(ErrorCode::InvalidArgument)?;
    let mut frame = false;
    while !data.is_empty() {
        data = data
            .strip_prefix(&[0xff])
            .ok_or(ErrorCode::InvalidArgument)?;
        while let Some(rest) = data.strip_prefix(&[0xff]) {
            data = rest;
        }
        let &[marker, high, low, ..] = data else {
            return Err(ErrorCode::InvalidArgument);
        };
        let end = usize::from(u16::from_be_bytes([high, low])) + 1;
        let segment = data.get(3..end).ok_or(ErrorCode::InvalidArgument)?;
        data = &data[end..];
        match marker {
            0xc0..=0xc2 if !frame => {
                let &[8, hh, hl, wh, wl, channels, ..] = segment else {
                    return Err(ErrorCode::InvalidArgument);
                };
                let height = u16::from_be_bytes([hh, hl]);
                let width = u16::from_be_bytes([wh, wl]);
                if !(1..=MAX_SIDE).contains(&width)
                    || !(1..=MAX_SIDE).contains(&height)
                    || !matches!(channels, 1 | 3)
                    || segment.len() != 6 + 3 * usize::from(channels)
                {
                    return Err(ErrorCode::InvalidArgument);
                }
                frame = true;
            }
            0xda if frame && segment.len() >= 6 && !data.is_empty() => return Ok(()),
            0xc4 | 0xdb | 0xdd | 0xe0..=0xef | 0xfe => {}
            _ => return Err(ErrorCode::InvalidArgument),
        }
    }
    Err(ErrorCode::InvalidArgument)
}
