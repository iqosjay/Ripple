use crate::{array, bytes, get, guard, projection, request, utf8};
use jni::{
    objects::{JByteArray, JClass},
    sys::{jboolean, jbyteArray, jobject},
    JNIEnv,
};
use ripple_client_core::valid_email;
use zeroize::Zeroizing;

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeValidEmail"]
pub extern "system" fn ripple_valid_email(
    env: JNIEnv,
    _class: JClass,
    address: JByteArray,
) -> jboolean {
    guard(0, || {
        utf8(&env, address, 254)
            .is_ok_and(|email| valid_email(&email))
            .into()
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeRequestCode"]
pub extern "system" fn ripple_request_code(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    address: JByteArray,
    operation: JByteArray,
    reset: jboolean,
) -> i32 {
    request(handle, |s| {
        s.challenge = Default::default();
        let email = utf8(&env, address, 254)?;
        let op = bytes(&env, operation, 16)?;
        let result = if reset != 0 {
            s.client.request_reset_code(&email, &op)
        } else {
            s.client.request_code(&email, &op)
        };
        match result {
            Ok(challenge) => s.challenge = challenge,
            Err(status) => {
                s.challenge.resend_after_ms = s.client.retry_after_ms();
                return Err(status.into());
            }
        }
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeChallengeId"]
pub extern "system" fn ripple_challenge_id(env: JNIEnv, _class: JClass, handle: i64) -> jbyteArray {
    get(handle, |s| array(&env, &s.challenge.challenge_id))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeResendAfterMs"]
pub extern "system" fn ripple_resend_after_ms(_env: JNIEnv, _class: JClass, handle: i64) -> i64 {
    get(handle, |s| Ok(s.challenge.resend_after_ms.into()))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeSetPassword"]
pub extern "system" fn ripple_set_password(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    address: JByteArray,
    code: JByteArray,
    challenge: JByteArray,
    operation: JByteArray,
    password: JByteArray,
    reset: jboolean,
) -> i32 {
    request(handle, |s| {
        let email = utf8(&env, address, 254)?;
        let code = Zeroizing::new(utf8(&env, code, 6)?);
        let challenge = bytes(&env, challenge, 16)?;
        let op = bytes(&env, operation, 16)?;
        let password = Zeroizing::new(bytes(&env, password, 512)?);
        if reset != 0 {
            s.client
                .reset_password(&email, &code, &challenge, &op, &password)?;
        } else {
            s.client
                .register(&email, &code, &challenge, &op, &password)?;
        }
        s.challenge = Default::default();
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativePasswordLogin"]
pub extern "system" fn ripple_password_login(
    env: JNIEnv,
    _class: JClass,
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

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeSetDeviceSecret"]
pub extern "system" fn ripple_set_device_secret(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    secret: JByteArray,
) -> i32 {
    request(handle, |s| {
        let key = Zeroizing::new(bytes(&env, secret, 32)?);
        s.client.set_device_secret(&key)?;
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeDeviceSecret"]
pub extern "system" fn ripple_device_secret(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
) -> jbyteArray {
    get(handle, |s| array(&env, s.client.device_secret()))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeResume"]
pub extern "system" fn ripple_resume(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    token: JByteArray,
) -> i32 {
    request(handle, |s| {
        let access = Zeroizing::new(bytes(&env, token, 32)?);
        s.client.resume(&access)?;
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeRefresh"]
pub extern "system" fn ripple_refresh(
    env: JNIEnv,
    _class: JClass,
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

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeToken"]
pub extern "system" fn ripple_token(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    refresh: jboolean,
) -> jbyteArray {
    get(handle, |s| array(&env, s.client.token(refresh != 0)))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeUserId"]
pub extern "system" fn ripple_user_id(_env: JNIEnv, _class: JClass, handle: i64) -> i32 {
    get(handle, |s| Ok(s.client.user_id()))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeLogout"]
pub extern "system" fn ripple_logout(_env: JNIEnv, _class: JClass, handle: i64) -> i32 {
    request(handle, |s| {
        s.client.logout()?;
        s.profile = None;
        s.challenge = Default::default();
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeSupportsProfiles"]
pub extern "system" fn ripple_supports_profiles(
    _env: JNIEnv,
    _class: JClass,
    handle: i64,
) -> jboolean {
    get(handle, |s| Ok(s.client.supports_profiles().into()))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeAccountEmail"]
pub extern "system" fn ripple_account_email(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
) -> jbyteArray {
    get(handle, |s| array(&env, s.client.account_email().as_bytes()))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeFindUser"]
pub extern "system" fn ripple_find_user(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    query: JByteArray,
) -> i32 {
    request(handle, |s| {
        s.profile = None;
        s.profile = Some(s.client.lookup_user(&utf8(&env, query, 254)?)?);
        Ok(())
    })
}

pub(super) fn optional_text(
    env: &JNIEnv,
    value: JByteArray,
    max_bytes: i32,
) -> crate::Result<Option<String>> {
    (!value.is_null())
        .then(|| utf8(env, value, max_bytes))
        .transpose()
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeUpdateProfile"]
pub extern "system" fn ripple_update_profile(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    operation: JByteArray,
    nickname: JByteArray,
    avatar: JByteArray,
    bio: JByteArray,
    gender: JByteArray,
) -> i32 {
    request(handle, |s| {
        s.profile = None;
        let op = bytes(&env, operation, 16)?;
        let nickname = optional_text(&env, nickname, 128)?;
        let bio = optional_text(&env, bio, 560)?;
        let gender = optional_text(&env, gender, 128)?;
        let avatar = (!avatar.is_null())
            .then(|| bytes(&env, avatar, 1024 * 1024))
            .transpose()?;
        s.profile = Some(s.client.update_profile(
            &op,
            nickname.as_deref(),
            avatar.as_deref(),
            bio.as_deref(),
            gender.as_deref(),
        )?);
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeProfile"]
pub extern "system" fn ripple_profile(mut env: JNIEnv, _class: JClass, handle: i64) -> jobject {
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
