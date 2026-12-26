use crate::debug_password_data::{DIGEST, ITERATIONS, SALT};
use jni::{
    objects::{JByteArray, JClass},
    sys::jboolean,
    JNIEnv,
};
use ring::pbkdf2::{self, PBKDF2_HMAC_SHA256};
use std::num::NonZeroU32;
use zeroize::Zeroizing;

const LENGTH: usize = 6;
const ROUNDS: NonZeroU32 = NonZeroU32::new(ITERATIONS).unwrap();
const _: () = assert!(ITERATIONS >= 600_000);

fn matches(input: &[u8], salt: &[u8; 16], digest: &[u8; 32]) -> bool {
    // Check the exact format before HMAC padding can hide trailing NUL bytes.
    input.len() == LENGTH
        && input.iter().all(u8::is_ascii_digit)
        && pbkdf2::verify(PBKDF2_HMAC_SHA256, ROUNDS, salt, input, digest).is_ok()
}

#[export_name = "Java_com_roy_android_ripple_core_RippleCore_verifyDebugPassword"]
pub extern "system" fn verify(env: JNIEnv, _class: JClass, input: JByteArray) -> jboolean {
    crate::guard(0, || {
        if input.is_null() || env.get_array_length(&input).ok() != Some(LENGTH as i32) {
            return 0;
        }
        let mut pin = Zeroizing::new([0i8; LENGTH]);
        if env.get_byte_array_region(&input, 0, pin.as_mut()).is_err() {
            return 0;
        }
        // JNI bytes are signed. Both views share the same bounded, zeroized stack buffer.
        let bytes = unsafe { std::slice::from_raw_parts(pin.as_ptr().cast::<u8>(), LENGTH) };
        jboolean::from(matches(bytes, &SALT, &DIGEST))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_variants(pin: &[u8], salt: &[u8; 16], digest: &[u8; 32]) {
        assert!(matches(pin, salt, digest));
        assert!(!matches(&[], salt, digest));
        assert!(!matches(&pin[..LENGTH - 1], salt, digest));
        let mut changed = Zeroizing::new(pin.to_vec());
        changed.push(0);
        assert!(!matches(&changed, salt, digest));
        changed.pop();
        changed[2] = if pin[2] == b'0' { b'1' } else { b'0' };
        assert!(!matches(&changed, salt, digest));
        changed[2] = b'x';
        assert!(!matches(&changed, salt, digest));
        changed[2] = 0;
        assert!(!matches(&changed, salt, digest));
    }

    #[test]
    fn debug_password_format_and_verification() {
        let salt = [0x5a; 16];
        let example = b"048136";
        let mut digest = [0; 32];
        pbkdf2::derive(PBKDF2_HMAC_SHA256, ROUNDS, &salt, example, &mut digest);
        check_variants(example, &salt, &digest);
    }

    #[test]
    #[ignore = "Requires an explicitly provided local verifier fixture"]
    fn debug_password_private_fixture() {
        use std::io::Read;
        let path = std::env::var_os("RIPPLE_TEST_DEBUG_PASSWORD_FILE").unwrap();
        let mut data = Zeroizing::new(Vec::with_capacity(LENGTH + 3));
        std::fs::File::open(path)
            .unwrap()
            .take((LENGTH + 3) as u64)
            .read_to_end(&mut data)
            .unwrap();
        assert!(matches!(data.get(LENGTH..), Some(b"" | b"\n" | b"\r\n")));
        check_variants(&data[..LENGTH], &SALT, &DIGEST);
    }
}
