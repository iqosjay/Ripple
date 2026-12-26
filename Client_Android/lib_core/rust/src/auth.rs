use crate::{array, bytes, get, guard, projection, request, utf8};
use jni::{
    objects::JByteArray,
    sys::{jboolean, jbyteArray, jobject},
    JNIEnv,
};
use ripple_client_core::valid_email;
use zeroize::Zeroizing;

#[no_mangle]
pub extern "C" fn ripple_valid_email(env: JNIEnv, address: JByteArray) -> jboolean {
    guard(0, || {
        utf8(&env, address, 254)
            .is_ok_and(|email| valid_email(&email))
            .into()
    })
}

#[no_mangle]
pub extern "C" fn ripple_request_code(
    env: JNIEnv,
    handle: i64,
    address: JByteArray,
    operation: JByteArray,
) -> i32 {
    request(handle, |s| {
        s.challenge = Default::default();
        let email = utf8(&env, address, 254)?;
        let op = bytes(&env, operation, 16)?;
        match s.client.request_code(&email, &op) {
            Ok(challenge) => s.challenge = challenge,
            Err(status) => {
                s.challenge.resend_after_ms = s.client.retry_after_ms();
                return Err(status.into());
            }
        }
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn ripple_challenge_id(env: JNIEnv, handle: i64) -> jbyteArray {
    get(handle, |s| array(&env, &s.challenge.challenge_id))
}

#[no_mangle]
pub extern "C" fn ripple_resend_after_ms(_env: JNIEnv, handle: i64) -> i64 {
    get(handle, |s| Ok(s.challenge.resend_after_ms.into()))
}

#[no_mangle]
pub extern "C" fn ripple_register(
    env: JNIEnv,
    handle: i64,
    address: JByteArray,
    code: JByteArray,
    challenge: JByteArray,
    operation: JByteArray,
    password: JByteArray,
) -> i32 {
    request(handle, |s| {
        let email = utf8(&env, address, 254)?;
        let code = Zeroizing::new(utf8(&env, code, 6)?);
        let challenge = bytes(&env, challenge, 16)?;
        let op = bytes(&env, operation, 16)?;
        let password = Zeroizing::new(bytes(&env, password, 512)?);
        s.client
            .register(&email, &code, &challenge, &op, &password)?;
        s.challenge = Default::default();
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn ripple_password_login(
    env: JNIEnv,
    handle: i64,
    address: JByteArray,
    password: JByteArray,
) -> i32 {
    request(handle, |s| {
        let email = utf8(&env, address, 254)?;
        let password = Zeroizing::new(bytes(&env, password, 512)?);
        s.client.login(&email, &password)?;
        s.challenge = Default::default();
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn ripple_resume(env: JNIEnv, handle: i64, token: JByteArray) -> i32 {
    request(handle, |s| {
        let access = Zeroizing::new(bytes(&env, token, 32)?);
        s.client.resume(&access)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn ripple_refresh(
    env: JNIEnv,
    handle: i64,
    token: JByteArray,
    operation: JByteArray,
) -> i32 {
    request(handle, |s| {
        let op = bytes(&env, operation, 16)?;
        let refresh = Zeroizing::new(bytes(&env, token, 32)?);
        s.client.refresh(&refresh, &op)?;
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn ripple_token(env: JNIEnv, handle: i64, refresh: jboolean) -> jbyteArray {
    get(handle, |s| array(&env, s.client.token(refresh != 0)))
}

#[no_mangle]
pub extern "C" fn ripple_user_id(_env: JNIEnv, handle: i64) -> i32 {
    get(handle, |s| Ok(s.client.user_id()))
}

#[no_mangle]
pub extern "C" fn ripple_logout(_env: JNIEnv, handle: i64) -> i32 {
    request(handle, |s| {
        s.client.logout()?;
        s.profile = None;
        s.challenge = Default::default();
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn ripple_supports_profiles(_env: JNIEnv, handle: i64) -> jboolean {
    get(handle, |s| Ok(s.client.supports_profiles().into()))
}

#[no_mangle]
pub extern "C" fn ripple_find_user(_env: JNIEnv, handle: i64, user_id: i32) -> i32 {
    request(handle, |s| {
        s.profile = None;
        s.profile = Some(s.client.find_user(user_id)?);
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn ripple_update_profile(
    env: JNIEnv,
    handle: i64,
    operation: JByteArray,
    nickname: JByteArray,
    avatar: JByteArray,
) -> i32 {
    request(handle, |s| {
        s.profile = None;
        let op = bytes(&env, operation, 16)?;
        let nickname = (!nickname.is_null())
            .then(|| utf8(&env, nickname, 128))
            .transpose()?;
        let avatar = (!avatar.is_null())
            .then(|| bytes(&env, avatar, 1024 * 1024))
            .transpose()?;
        s.profile = Some(
            s.client
                .update_profile(&op, nickname.as_deref(), avatar.as_deref())?,
        );
        Ok(())
    })
}

#[no_mangle]
pub extern "C" fn ripple_profile(mut env: JNIEnv, handle: i64) -> jobject {
    get(handle, |s| match &s.profile {
        Some(user) => Ok(projection::profile(&mut env, user)?.into_raw()),
        None => Ok(std::ptr::null_mut()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_email_boundaries() {
        assert!(valid_email("a.b+_%1@sub-1.example.test"));
        for address in [
            "", "@a.b", "a", "a@@b.c", ".a@b.c", "a.@b.c", "a..b@c.d", "a b@c.d", "a@b", "a@.b",
            "a@b.", "a@b..c", "a@-b.c", "a@b.c-", "a@b_.c", "a@b.c\n", "A@b.c", "涟@b.c",
        ] {
            assert!(!valid_email(address));
        }
        let label = "d".repeat(63);
        let full = format!("{}@{label}.{label}.{}", "a".repeat(64), "x".repeat(61));
        assert_eq!(full.len(), 254);
        assert!(valid_email(&full));
        assert!(!valid_email(&format!("{full}x")));
        assert!(!valid_email(&format!("{}@b.c", "a".repeat(65))));
        assert!(!valid_email(&format!("a@{label}b.c")));
    }
}
