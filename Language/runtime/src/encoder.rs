use std::io;

pub struct Encoder {
    data: Vec<u8>,
    limit: usize,
    layer: u32,
}

impl Encoder {
    pub(crate) fn new(limit: usize, layer: u32) -> Self {
        Self {
            data: Vec::with_capacity(limit.min(128)),
            limit,
            layer,
        }
    }

    pub fn layer(&self) -> u32 {
        self.layer
    }

    pub fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > self.limit - self.data.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "RL record too large",
            ));
        }
        self.data.extend_from_slice(bytes);
        Ok(())
    }

    #[inline]
    pub fn varuint(&mut self, value: u32) -> io::Result<()> {
        self.varulong(u64::from(value))
    }

    pub fn varulong(&mut self, mut value: u64) -> io::Result<()> {
        if value < 128 {
            return self.append(&[value as u8]);
        }
        // Check the entire field against the record budget before committing any bytes.
        let mut bytes = [0u8; 10];
        let mut used = 0;
        while value >= 128 {
            bytes[used] = value as u8 | 0x80;
            value >>= 7;
            used += 1;
        }
        bytes[used] = value as u8;
        self.append(&bytes[..=used])
    }

    pub(crate) fn count(&mut self, length: usize) -> io::Result<()> {
        if length > super::MAX_LIST {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "RL list too long",
            ));
        }
        self.append(&super::VECTOR.to_le_bytes())?;
        self.append(&(length as u32).to_le_bytes())
    }

    pub(crate) fn bytes(&mut self, data: &[u8]) -> io::Result<()> {
        let len = data.len();
        let head = match len {
            0..=253 => {
                self.append(&[len as u8])?;
                1
            }
            254..=0xff_ffff => {
                self.append(&((len as u32) << 8 | 254).to_le_bytes())?;
                4
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "RL bytes exceed 24 bits",
                ))
            }
        };
        self.append(data)?;
        self.append(&[0; 3][..(4 - (len + head) % 4) % 4])
    }

    pub(crate) fn finish(self) -> Vec<u8> {
        self.data
    }
}
