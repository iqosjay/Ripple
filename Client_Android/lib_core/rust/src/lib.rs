//! JNI entry points for Android. Java owns scheduling, Rust owns communication and storage.
use jni::{
    objects::{JByteArray, JClass, JLongArray, JString},
    sys::{jboolean, jbyteArray, jintArray, jlongArray},
    JNIEnv,
};
use ripple_client_core::{rl, Client, Signal, Status};
use std::{
    collections::HashMap,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicI64, Ordering},
        Arc, LazyLock, Mutex,
    },
};

mod auth;
mod calls;
mod debug_password;
mod debug_password_data;
#[cfg(any(target_os = "android", feature = "host-sqlite"))]
mod jni_sqlite;
#[cfg(all(test, not(target_os = "android")))]
mod jvm_test;
mod messaging;
mod projection;
mod security;
mod session;

struct State {
    client: Client,
    security: ripple_client_core::SecurityCenter,
    challenge: rl::RegistrationCodeResponse,
    profile: Option<rl::User>,
}

// Signals must stay usable while the worker blocks in await_updates or a transfer.
struct Connection {
    signal: Signal,
    state: Mutex<State>,
}

static CONNECTIONS: LazyLock<Mutex<HashMap<i64, Arc<Connection>>>> = LazyLock::new(Mutex::default);

fn next_handle() -> i64 {
    static HANDLE: AtomicI64 = AtomicI64::new(1);
    HANDLE.fetch_add(1, Ordering::Relaxed)
}

// Never unwind through JNI. Leave any pending Java exception intact.
fn guard<T>(fallback: T, body: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(body)).unwrap_or(fallback)
}

#[derive(Debug)]
struct Failure(Status);

impl From<Status> for Failure {
    fn from(status: Status) -> Self {
        Self(status)
    }
}

impl From<jni::errors::Error> for Failure {
    fn from(_: jni::errors::Error) -> Self {
        Self(Status::Io)
    }
}

type Result<T> = std::result::Result<T, Failure>;

fn status(f: impl FnOnce() -> Result<()>) -> i32 {
    guard(Status::Io as i32, || match f() {
        Ok(()) => 0,
        Err(Failure(status)) => status as i32,
    })
}

fn connection(handle: i64) -> Result<Arc<Connection>> {
    let entries = CONNECTIONS.lock().map_err(|_| Status::Io)?;
    entries.get(&handle).cloned().ok_or(Status::Io.into())
}

fn access<T>(handle: i64, f: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    let entry = connection(handle)?;
    let mut state = entry.state.lock().map_err(|_| Status::Io)?;
    f(&mut state)
}

fn request(handle: i64, f: impl FnOnce(&mut State) -> Result<()>) -> i32 {
    status(|| access(handle, f))
}

fn get<T: Default>(handle: i64, f: impl FnOnce(&mut State) -> Result<T>) -> T {
    guard(T::default(), || access(handle, f).unwrap_or_default())
}

// Check before allocating. In particular a rejected avatar must never become an empty upload.
fn bytes(env: &JNIEnv, input: JByteArray, max: i32) -> Result<Vec<u8>> {
    if input.is_null() || env.get_array_length(&input)? > max {
        return Err(Status::Invalid.into());
    }
    Ok(env.convert_byte_array(input)?)
}

fn utf8(env: &JNIEnv, input: JByteArray, max: i32) -> Result<String> {
    String::from_utf8(bytes(env, input, max)?).map_err(|_| Status::Invalid.into())
}

fn array(env: &JNIEnv, data: &[u8]) -> Result<jbyteArray> {
    Ok(env.byte_array_from_slice(data)?.into_raw())
}

fn valid_address(ip: &str) -> bool {
    ip.parse::<std::net::Ipv4Addr>().is_ok_and(|address| {
        !address.is_unspecified() && !address.is_multicast() && !address.is_broadcast()
    })
}

fn open(env: &JNIEnv, ip: &str, port: i32, pem: JByteArray, device: JByteArray) -> Result<Client> {
    let port = u16::try_from(port).map_err(|_| Status::Invalid)?;
    if port == 0 || !valid_address(ip) {
        return Err(Status::Invalid.into());
    }
    let ca = bytes(env, pem, 64 * 1024)?;
    let device = bytes(env, device, 16)?;
    Ok(Client::open(ip, port, &ca, &device, rl::Platform::Android)?)
}

#[export_name = "Java_com_roy_android_ripple_core_RippleCore_probe"]
pub extern "system" fn ripple_probe(
    mut env: JNIEnv,
    _class: JClass,
    ip: JString,
    port: i32,
    pem: JByteArray,
    device: JByteArray,
) -> i32 {
    status(|| {
        if ip.is_null() || !(7..=15).contains(&env.call_method(&ip, "length", "()I", &[])?.i()?) {
            return Err(Status::Invalid.into());
        }
        let address: String = env.get_string(&ip)?.into();
        open(&env, &address, port, pem, device)?;
        Ok(())
    })
    .min(Status::Protocol as i32)
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeOpen"]
pub extern "system" fn ripple_open(
    env: JNIEnv,
    _class: JClass,
    output: JLongArray,
    ip: JByteArray,
    port: i32,
    pem: JByteArray,
    device: JByteArray,
) -> i32 {
    status(|| {
        if output.is_null() || env.get_array_length(&output)? != 1 {
            return Err(Status::Invalid.into());
        }
        let client = open(&env, &utf8(&env, ip, 15)?, port, pem, device)?;
        let connection = Arc::new(Connection {
            signal: client.signal(),
            state: Mutex::new(State {
                client,
                security: Default::default(),
                challenge: Default::default(),
                profile: None,
            }),
        });
        let id = next_handle();
        let mut entries = CONNECTIONS.lock().map_err(|_| Status::Io)?;
        env.set_long_array_region(output, 0, &[id])?;
        entries.insert(id, connection);
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeClose"]
pub extern "system" fn ripple_close(_env: JNIEnv, _class: JClass, handle: i64) {
    guard((), || {
        // Drop the connection and its Tokio runtime outside the registry lock.
        let entry = CONNECTIONS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&handle);
        drop(entry);
    });
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeCancelTransfer"]
pub extern "system" fn ripple_cancel_transfer(_env: JNIEnv, _class: JClass, handle: i64) {
    guard((), || {
        if let Ok(entry) = connection(handle) {
            entry.signal.cancel_transfer();
        }
    });
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeWake"]
pub extern "system" fn ripple_wake(_env: JNIEnv, _class: JClass, handle: i64) {
    guard((), || {
        if let Ok(entry) = connection(handle) {
            entry.signal.wake();
        }
    });
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativePoll"]
pub extern "system" fn ripple_poll(_env: JNIEnv, _class: JClass, handle: i64, after: i64) -> i32 {
    request(handle, |s| Ok(s.client.poll(after)?))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeAwaitUpdates"]
pub extern "system" fn ripple_await_updates(
    _env: JNIEnv,
    _class: JClass,
    handle: i64,
    after: i64,
    timeout_ms: i32,
) -> i32 {
    request(handle, |s| Ok(s.client.await_updates(after, timeout_ms)?))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeTakeGroupChange"]
pub extern "system" fn ripple_take_group_change(
    _env: JNIEnv,
    _class: JClass,
    handle: i64,
) -> jboolean {
    get(handle, |s| Ok(s.client.take_group_change().into()))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeTakeInboxChange"]
pub extern "system" fn ripple_take_inbox_change(
    _env: JNIEnv,
    _class: JClass,
    handle: i64,
) -> jboolean {
    get(handle, |s| Ok(s.client.take_inbox_change().into()))
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeSetChatAction"]
pub extern "system" fn ripple_set_chat_action(
    _env: JNIEnv,
    _class: JClass,
    handle: i64,
    peer: i32,
    kind: i32,
) -> i32 {
    request(handle, |s| {
        let action = rl::ChatAction::try_from(kind).map_err(|_| Status::Invalid)?;
        Ok(s.client.set_chat_action(peer, action)?)
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeTakeChatActions"]
pub extern "system" fn ripple_take_chat_actions(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
) -> jintArray {
    get(handle, |s| {
        let changes = s.client.take_chat_actions();
        if changes.is_empty() {
            return Ok(std::ptr::null_mut());
        }
        // A single primitive array avoids a local JNI reference for each active peer.
        let mut data = Vec::with_capacity(changes.len() * 3);
        for change in changes {
            data.extend([change.peer_id, change.action as i32, change.remaining_ms]);
        }
        let result = env.new_int_array(i32::try_from(data.len()).map_err(|_| Status::Protocol)?)?;
        env.set_int_array_region(&result, 0, &data)?;
        Ok(result.into_raw())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeTakeProfileChanges"]
pub extern "system" fn ripple_take_profile_changes(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
) -> jlongArray {
    get(handle, |s| {
        let changes = s.client.take_profile_changes();
        if changes.is_empty() {
            return Ok(std::ptr::null_mut());
        }
        Ok(projection::profile_changes(&env, changes)?.into_raw())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_is_explicit_unicast_ipv4() {
        assert!(valid_address("127.0.0.1"));
        assert!(valid_address("192.168.1.10"));
        for invalid in [
            "",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::ffff:10.0.0.1",
            "example.test",
        ] {
            assert!(!valid_address(invalid));
        }
    }

    #[test]
    fn session_handles_are_opaque_and_not_interchangeable() {
        let controller = session::create(2);
        for id in [controller, -1, 0, i64::MAX] {
            assert_eq!(
                request(id, |_| panic!("invalid handle reached client")),
                Status::Io as i32
            );
        }
        session::destroy(controller);
    }
}
