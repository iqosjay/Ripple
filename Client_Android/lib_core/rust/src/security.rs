//! Keep cryptographic state in the shared client. JNI carries public display data only.
use super::*;
use ripple_client_core::SecurityCenter;

fn project(center: &SecurityCenter) -> Vec<u8> {
    let mut out = vec![center.platform as u8, center.devices.len() as u8];
    for d in &center.devices {
        out.push(d.platform as u8);
        out.extend(d.login_ms.to_be_bytes());
        out.extend(d.id.as_bytes());
    }
    out.push(center.tickets.len() as u8);
    for t in &center.tickets {
        out.extend(t.id.as_bytes());
        out.extend([t.source as u8, t.target as u8, t.state as u8]);
        for n in [t.created_ms, t.expires_ms, t.count] {
            out.extend(n.to_be_bytes());
        }
        out.extend(t.code.as_bytes());
    }
    out
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeSecurity"]
pub extern "system" fn security(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    method: i32,
    platform: i32,
    id: JByteArray,
    code: JByteArray,
) -> jbyteArray {
    get(handle, |s| {
        let center = match method {
            0 => s.client.security_center()?,
            1 => s.client.request_history(platform)?,
            2..=4 => {
                let id = utf8(&env, id, 32)?;
                let code = utf8(&env, code, 14)?;
                let t = s
                    .security
                    .tickets
                    .iter()
                    .find(|t| t.id == id && t.code == code)
                    .ok_or(Status::Invalid)?;
                if method == 4 {
                    s.client.continue_history(t)?
                } else {
                    s.client.review_history(t, method == 2)?
                }
            }
            _ => return Err(Status::Invalid.into()),
        };
        s.security = center;
        array(&env, &project(&s.security))
    })
}
