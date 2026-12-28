//! Positional Ripple Language records. Only top-level values have a format marker.
mod decoder;
mod encoder;
mod values;
#[cfg(test)]
mod varint_tests;

pub use decoder::Decoder;
pub use encoder::Encoder;
use std::io;

pub const VECTOR: u32 = 0x1cb5c415;
pub const TRUE: u32 = 0x997275b5;
pub const FALSE: u32 = 0xbc799737;
const MAX_RECORD: usize = 64 * 1024 * 1024;
const MAX_LIST: usize = 262_144;

pub fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

pub trait Constructor: Sized {
    fn accepts(id: u32) -> bool;
    fn read_params(id: u32, input: &mut Decoder<'_>) -> io::Result<Self>;
}

pub trait Wire: Sized {
    fn write(&self, output: &mut Encoder) -> io::Result<()>;
    fn read(input: &mut Decoder<'_>) -> io::Result<Self>;

    fn encode_to_vec(&self) -> io::Result<Vec<u8>> {
        self.encode_bounded(MAX_RECORD)
    }

    fn encode_bounded(&self, limit: usize) -> io::Result<Vec<u8>> {
        self.encode_prefixed(limit, &[])
    }

    /// Reserve the transport header in the same buffer as the body, including large media chunks.
    fn encode_prefixed(&self, limit: usize, prefix: &[u8]) -> io::Result<Vec<u8>> {
        self.encode_layer(limit, prefix, u32::MAX)
    }

    fn encode_layer(&self, limit: usize, prefix: &[u8], layer: u32) -> io::Result<Vec<u8>> {
        let mut output = Encoder::new(limit.min(MAX_RECORD).saturating_add(prefix.len()), layer);
        output.append(prefix)?;
        self.write(&mut output)?;
        Ok(output.finish())
    }

    fn decode(bytes: &[u8]) -> io::Result<Self> {
        Self::decode_layer(bytes, u32::MAX)
    }

    fn decode_layer(bytes: &[u8], layer: u32) -> io::Result<Self> {
        if bytes.len() > MAX_RECORD {
            return Err(invalid("RL record too large"));
        }
        let mut input = Decoder::new(bytes, layer);
        let result = Self::read(&mut input)?;
        if input.remaining() != 0 {
            return Err(invalid("trailing RL data"));
        }
        Ok(result)
    }

    fn write_list(values: &[Self], output: &mut Encoder) -> io::Result<()> {
        output.count(values.len())?;
        for value in values {
            value.write(output)?;
        }
        Ok(())
    }

    fn read_list(input: &mut Decoder<'_>) -> io::Result<Vec<Self>> {
        let len = input.count::<Self>()?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(len)
            .map_err(|_| invalid("RL list allocation"))?;
        for _ in 0..len {
            values.push(Self::read(input)?);
        }
        Ok(values)
    }
}

// Local-only storage records use the same representation as generated network types.
#[macro_export]
macro_rules! record {
    ($(#[$attr:meta])* $vis:vis struct $name:ident { $($field_vis:vis $field:ident: $ty:ty),* $(,)? }) => {
        $(#[$attr])*
        $vis struct $name { $($field_vis $field: $ty,)* }
        impl $crate::Wire for $name {
            fn write(&self, _output: &mut $crate::Encoder) -> std::io::Result<()> {
                $($crate::Wire::write(&self.$field, _output)?;)*
                Ok(())
            }
            fn read(_input: &mut $crate::Decoder<'_>) -> std::io::Result<Self> {
                Ok(Self { $($field: <$ty as $crate::Wire>::read(_input)?,)* })
            }
        }
    };
}
