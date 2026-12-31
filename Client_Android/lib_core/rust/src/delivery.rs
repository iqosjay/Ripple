//! Device-scoped outbox and withdrawal projection. The shared client owns the cursor.
use crate::{bytes, projection, request, utf8, Result};
use jni::{
    objects::{JByteArray, JClass, JObject, JValueGen::Int, JValueGen::Object},
    JNIEnv,
};
use ripple_client_core::{rl, Status};
use std::path::Path;

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeConfigureDelivery"]
pub extern "system" fn configure_delivery(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    directory: JByteArray,
) -> i32 {
    request(handle, |s| {
        let directory = utf8(&env, directory, 4096)?;
        let directory = Path::new(&directory);
        if !directory.is_absolute() {
            return Err(Status::Invalid.into());
        }
        Ok(s.client.configure_delivery(directory)?)
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeDeliveries"]
pub extern "system" fn deliveries(
    mut env: JNIEnv,
    _class: JClass,
    handle: i64,
    output: JObject,
) -> i32 {
    request(handle, |s| {
        if output.is_null() {
            return Err(Status::Invalid.into());
        }
        let sender_id = s.client.user_id();
        for peer in s.client.delivery_rooms()? {
            let ids = s.client.deleted_messages(peer)?;
            if !ids.is_empty() {
                env.with_local_frame(2, |env| -> Result<()> {
                    let array = env
                        .new_long_array(i32::try_from(ids.len()).map_err(|_| Status::Protocol)?)?;
                    env.set_long_array_region(&array, 0, &ids)?;
                    env.call_method(&output, "remove", "(I[J)V", &[Int(peer), Object(&array)])?;
                    Ok(())
                })?;
            }
            if peer <= 1 {
                continue;
            }
            for record in s.client.delivery_records(peer)? {
                env.with_local_frame(12, |env| -> Result<()> {
                    let operation = env.byte_array_from_slice(&record.operation)?;
                    let row = if record.deleted {
                        JObject::null()
                    } else {
                        let item = rl::ChatMessage {
                            key: Some(rl::MessageKey {
                                message_id: record.message_id,
                                ..Default::default()
                            }),
                            sender_id,
                            created_at: record.created_at,
                            client_message_id: record.operation,
                            body: Some(record.body),
                            ..Default::default()
                        };
                        projection::message(env, &item, 0)?
                    };
                    env.call_method(
                        &output,
                        "add",
                        "(III[BLcom/roy/android/ripple/core/RippleClient$Message;)V",
                        &[
                            Int(peer),
                            Int(record.state as i32),
                            Int(record.failure),
                            Object(&operation),
                            Object(&row),
                        ],
                    )?;
                    Ok(())
                })?;
            }
        }
        Ok(())
    })
}

#[export_name = "Java_com_roy_android_ripple_core_RippleClient_nativeAcknowledgeDelivery"]
pub extern "system" fn acknowledge_delivery(
    env: JNIEnv,
    _class: JClass,
    handle: i64,
    operation: JByteArray,
) -> i32 {
    request(handle, |s| {
        let operation = bytes(&env, operation, 16)?;
        Ok(s.client.acknowledge_delivery(&operation)?)
    })
}
