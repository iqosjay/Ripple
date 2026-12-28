use crate::{invalid, Decoder, Encoder, Wire};
use std::{collections::BTreeMap, io, mem};

macro_rules! number {
    ($($ty:ty),+) => {$(
        impl Wire for $ty {
            fn write(&self, output: &mut Encoder) -> io::Result<()> {
                output.append(&self.to_le_bytes())
            }
            fn read(input: &mut Decoder<'_>) -> io::Result<Self> {
                let bytes = input.take(mem::size_of::<Self>())?;
                Ok(Self::from_le_bytes(bytes.try_into().expect("fixed-width slice")))
            }
        }
    )+};
}
number!(u32, i32, u64, i64);

impl Wire for u8 {
    fn write(&self, output: &mut Encoder) -> io::Result<()> {
        output.append(&[*self])
    }
    fn read(input: &mut Decoder<'_>) -> io::Result<Self> {
        Ok(input.take(1)?[0])
    }
    fn write_list(values: &[u8], output: &mut Encoder) -> io::Result<()> {
        output.bytes(values)
    }
    fn read_list(input: &mut Decoder<'_>) -> io::Result<Vec<u8>> {
        Ok(input.bytes()?.to_vec())
    }
}

impl Wire for bool {
    fn write(&self, output: &mut Encoder) -> io::Result<()> {
        (if *self { super::TRUE } else { super::FALSE }).write(output)
    }
    fn read(input: &mut Decoder<'_>) -> io::Result<Self> {
        match u32::read(input)? {
            super::FALSE => Ok(false),
            super::TRUE => Ok(true),
            _ => Err(invalid("invalid RL flag")),
        }
    }
}

impl Wire for String {
    fn write(&self, output: &mut Encoder) -> io::Result<()> {
        output.bytes(self.as_bytes())
    }
    fn read(input: &mut Decoder<'_>) -> io::Result<Self> {
        std::str::from_utf8(input.bytes()?)
            .map(str::to_owned)
            .map_err(|_| invalid("invalid RL UTF-8"))
    }
}

impl<T: Wire> Wire for Option<T> {
    fn write(&self, output: &mut Encoder) -> io::Result<()> {
        self.is_some().write(output)?;
        if let Some(value) = self {
            value.write(output)?;
        }
        Ok(())
    }
    fn read(input: &mut Decoder<'_>) -> io::Result<Self> {
        if bool::read(input)? {
            Ok(Some(T::read(input)?))
        } else {
            Ok(None)
        }
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn write(&self, output: &mut Encoder) -> io::Result<()> {
        T::write_list(self, output)
    }
    fn read(input: &mut Decoder<'_>) -> io::Result<Self> {
        T::read_list(input)
    }
}

impl<T: Wire> Wire for Box<T> {
    fn write(&self, output: &mut Encoder) -> io::Result<()> {
        self.as_ref().write(output)
    }
    fn read(input: &mut Decoder<'_>) -> io::Result<Self> {
        input.charge(mem::size_of::<T>())?;
        Ok(Box::new(T::read(input)?))
    }
}

impl<K: Wire + Ord, V: Wire> Wire for BTreeMap<K, V> {
    fn write(&self, output: &mut Encoder) -> io::Result<()> {
        output.count(self.len())?;
        for (key, value) in self {
            key.write(output)?;
            value.write(output)?;
        }
        Ok(())
    }
    fn read(input: &mut Decoder<'_>) -> io::Result<Self> {
        let count = input.count::<(K, V)>()?;
        let mut result = Self::new();
        for _ in 0..count {
            let key = K::read(input)?;
            if result
                .last_key_value()
                .is_some_and(|(last, _)| last >= &key)
            {
                return Err(invalid("RL map keys out of order"));
            }
            result.insert(key, V::read(input)?);
        }
        Ok(result)
    }
}
