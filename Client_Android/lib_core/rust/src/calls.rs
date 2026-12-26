use super::*;
use jni::{
    objects::{JObject, JValue},
    sys::jobject,
};
use pb::{call_event::Update, signal::Content, CallKind, CallState};

fn state_result(body: impl FnOnce() -> Result<CallState>) -> i32 {
    guard(-(Status::Io as i32), || match body() {
        Ok(state) => state as i32,
        Err(Failure(status)) => -(status as i32),
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeWatchCalls"]
pub extern "system" fn watch_calls(
    _env: JNIEnv,
    _class: JClass,
    handle: i64,
    enabled: jboolean,
) -> i32 {
    request(handle, |state| {
        Ok(state.client.watch_calls(enabled != 0)?)
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeStartCall"]
pub extern "system" fn start_call(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    id: JByteArray,
    peer: i32,
    kind: i32,
) -> i32 {
    state_result(|| {
        access(handle, |state| {
            let kind = CallKind::try_from(kind).map_err(|_| Status::Invalid)?;
            Ok(state.client.start_call(&bytes(&env, id, 16)?, peer, kind)?)
        })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeChangeCall"]
pub extern "system" fn change_call(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    id: JByteArray,
    operation: JByteArray,
    target: i32,
) -> i32 {
    state_result(|| {
        access(handle, |state| {
            let target = CallState::try_from(target).map_err(|_| Status::Invalid)?;
            Ok(state.client.change_call(
                &bytes(&env, id, 16)?,
                &bytes(&env, operation, 16)?,
                target,
            )?)
        })
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeSendSignal"]
pub extern "system" fn send_signal(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    id: JByteArray,
    sequence: i64,
    kind: i32,
    data: JByteArray,
    mid: JByteArray,
    line: i32,
) -> i32 {
    request(handle, |state| {
        let content = match kind {
            3 => Content::OfferSdp(utf8(&env, data, 65536)?),
            4 => Content::AnswerSdp(utf8(&env, data, 65536)?),
            5 if line >= -1 => Content::Candidate(pb::IceCandidate {
                candidate: utf8(&env, data, 4096)?,
                sdp_mid: utf8(&env, mid, 256)?,
                sdp_mline_index: u32::try_from(line).ok(),
            }),
            _ => return Err(Status::Invalid.into()),
        };
        state.client.send_signal(pb::Signal {
            call_id: bytes(&env, id, 16)?,
            sequence: sequence.try_into().map_err(|_| Status::Invalid)?,
            content: Some(content),
        })?;
        Ok(())
    })
}

pub(super) fn project<'a>(env: &mut JNIEnv<'a>, event: pb::CallEvent) -> Result<JObject<'a>> {
    let (state, sequence, content) = match event.update.ok_or(Status::Protocol)? {
        Update::State(state) => (state, 0, None),
        Update::Signal(signal) => (0, signal.sequence as i64, signal.content),
    };
    let (kind, data, mid, line) = match content {
        None => (0, String::new(), String::new(), -1),
        Some(Content::OfferSdp(s)) => (3, s, String::new(), -1),
        Some(Content::AnswerSdp(s)) => (4, s, String::new(), -1),
        Some(Content::Candidate(c)) => (
            5,
            c.candidate,
            c.sdp_mid,
            c.sdp_mline_index.map_or(-1, |i| i as i32),
        ),
    };
    let id = env.byte_array_from_slice(&event.call_id)?;
    let data = env.byte_array_from_slice(data.as_bytes())?;
    let mid = env.byte_array_from_slice(mid.as_bytes())?;
    Ok(env.new_object(
        "com/roy/android/ripple/core/RippleClient$CallEvent",
        "([BIIIJI[B[BI)V",
        &[
            JValue::Object(&id),
            JValue::Int(event.peer_id),
            JValue::Int(event.kind),
            JValue::Int(state),
            JValue::Long(sequence),
            JValue::Int(kind),
            JValue::Object(&data),
            JValue::Object(&mid),
            JValue::Int(line),
        ],
    )?)
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeTakeCallEvent"]
pub extern "system" fn take_call_event(mut env: JNIEnv, _class: JClass, handle: i64) -> jobject {
    get(handle, |state| match state.client.take_call_event() {
        Some(event) => Ok(project(&mut env, event)?.into_raw()),
        None => Ok(std::ptr::null_mut()),
    })
}

pub(super) fn project_ice<'a>(env: &mut JNIEnv<'a>, ice: pb::CallIce) -> Result<JObject<'a>> {
    let username = zeroize::Zeroizing::new(ice.username);
    let credential = zeroize::Zeroizing::new(ice.credential);
    let urls = env.new_object_array(ice.urls.len() as i32, "java/lang/String", JObject::null())?;
    for (i, url) in ice.urls.iter().enumerate() {
        let value = env.auto_local(env.new_string(url)?);
        env.set_object_array_element(&urls, i as i32, &value)?;
    }
    let user = env.new_string(username.as_str())?;
    let password = env.new_string(credential.as_str())?;
    Ok(env.new_object(
        "com/roy/android/ripple/core/RippleClient$CallIce",
        "([Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
        &[
            JValue::Object(&urls),
            JValue::Object(&user),
            JValue::Object(&password),
        ],
    )?)
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeTakeCallIce"]
pub extern "system" fn take_call_ice(
    mut env: JNIEnv,
    _class: JClass,
    handle: i64,
    id: JByteArray,
) -> jobject {
    get(handle, |state| {
        match state.client.take_call_ice(&bytes(&env, id, 16)?) {
            Some(ice) => Ok(project_ice(&mut env, ice)?.into_raw()),
            None => Ok(std::ptr::null_mut()),
        }
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleCore_micLevel"]
pub extern "system" fn mic_level(
    env: JNIEnv,
    _class: JClass,
    pcm: JByteArray,
    channels: i32,
) -> f32 {
    guard(0.0, || {
        let Ok(samples) = bytes(&env, pcm, 16384) else {
            return 0.0;
        };
        let samples = zeroize::Zeroizing::new(samples);
        if !(1..=2).contains(&channels) || samples.len() % (channels as usize * 2) != 0 {
            return 0.0;
        }
        let frame = samples
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>();
        ripple_client_core::mic_level(&zeroize::Zeroizing::new(frame))
    })
}
