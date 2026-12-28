use ripple_wire::{
    rl::{self, ErrorCode},
    LAYER,
};

use super::RequestContext;
use crate::common::valid_id;

pub(super) fn check_envelope(
    context: &mut RequestContext,
    frame: &rl::Frame,
) -> Result<(), ErrorCode> {
    if !context.register(frame.request_id) {
        return Err(ErrorCode::Protocol);
    }
    Ok(())
}

pub(super) fn validate_hello(layer: u32, hello: rl::HelloRequest) -> Result<rl::Device, ErrorCode> {
    if !(1..=LAYER).contains(&layer) {
        return Err(ErrorCode::UnsupportedVersion);
    }
    let device = hello.device.ok_or(ErrorCode::InvalidArgument)?;
    if !matches!(
        device.platform(),
        rl::Platform::Android | rl::Platform::WindowsCli | rl::Platform::WindowsDesktop
    ) || !valid_id(&device.device_id)
        || hello.client_version.trim().is_empty()
    {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(device)
}

pub(super) fn close_after_error(context: &RequestContext, code: ErrorCode) -> bool {
    context.layer.is_none()
        || matches!(
            code,
            ErrorCode::Protocol | ErrorCode::UnsupportedVersion | ErrorCode::SessionReplaced
        )
}
