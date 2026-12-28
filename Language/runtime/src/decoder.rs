use crate::{invalid, Wire};
use std::{io, mem};

pub struct Decoder<'a> {
    data: &'a [u8],
    budget: usize,
    layer: u32,
}

impl<'a> Decoder<'a> {
    pub(crate) fn new(data: &'a [u8], layer: u32) -> Self {
        // A tiny packet must not be able to allocate a huge list, including zero-sized items.
        Self {
            data,
            layer,
            budget: data
                .len()
                .saturating_mul(32)
                .saturating_add(4096)
                .min(super::MAX_RECORD * 2),
        }
    }

    pub fn layer(&self) -> u32 {
        self.layer
    }

    pub fn remaining(&self) -> usize {
        self.data.len()
    }

    pub fn take(&mut self, length: usize) -> io::Result<&'a [u8]> {
        let (value, tail) = self
            .data
            .split_at_checked(length)
            .ok_or_else(|| invalid("truncated RL record"))?;
        self.data = tail;
        Ok(value)
    }

    #[inline]
    pub fn varuint(&mut self) -> io::Result<u32> {
        self.unsigned::<32>().map(|value| value as u32)
    }

    #[inline]
    pub fn varulong(&mut self) -> io::Result<u64> {
        self.unsigned::<64>()
    }

    fn unsigned<const BITS: u32>(&mut self) -> io::Result<u64> {
        let mut value = 0u64;
        let mut shift = 0;
        loop {
            let byte = u8::read(self)?;
            // At the last group even a continuation bit is an overflow. Never read past it.
            if shift + 7 >= BITS && byte >= 1u8 << (BITS - shift) {
                return Err(invalid("RL varint overflow"));
            }
            value |= u64::from(byte & 0x7f) << shift;
            if byte < 128 {
                if shift != 0 && byte == 0 {
                    return Err(invalid("noncanonical RL varint"));
                }
                return Ok(value);
            }
            shift += 7;
        }
    }

    pub(crate) fn charge(&mut self, size: usize) -> io::Result<()> {
        self.budget = self
            .budget
            .checked_sub(size)
            .ok_or_else(|| invalid("RL allocation budget exceeded"))?;
        Ok(())
    }

    pub(crate) fn count<T>(&mut self) -> io::Result<usize> {
        if u32::read(self)? != super::VECTOR {
            return Err(invalid("invalid vector constructor"));
        }
        let len = u32::read(self)? as usize;
        if len > super::MAX_LIST {
            return Err(invalid("RL list too long"));
        }
        let size = len
            .checked_mul(mem::size_of::<T>().max(1))
            .ok_or_else(|| invalid("RL list overflow"))?;
        self.charge(size)?;
        Ok(len)
    }

    pub(crate) fn bytes(&mut self) -> io::Result<&'a [u8]> {
        let first = u8::read(self)?;
        let (len, head) = match first {
            0..=253 => (first as usize, 1),
            254 => {
                let size = self.take(3)?;
                let len = u32::from_le_bytes([size[0], size[1], size[2], 0]) as usize;
                if len < 254 {
                    return Err(invalid("noncanonical byte length"));
                }
                (len, 4)
            }
            _ => return Err(invalid("invalid byte length")),
        };
        self.charge(len)?;
        let value = self.take(len)?;
        if self
            .take((4 - (len + head) % 4) % 4)?
            .iter()
            .any(|b| *b != 0)
        {
            return Err(invalid("nonzero padding"));
        }
        Ok(value)
    }
}
