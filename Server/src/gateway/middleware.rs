use ripple_wire::{
    pb::{self, ErrorCode},
    VERSION,
};

use super::RequestContext;
use crate::common::valid_id;

pub(super) fn check_envelope(
    context: &mut RequestContext,
    frame: &pb::Frame,
) -> Result<(), ErrorCode> {
    if !context.register(frame.request_id) {
        return Err(ErrorCode::Protocol);
    }
    if frame.version != VERSION {
        return Err(ErrorCode::UnsupportedVersion);
    }
    Ok(())
}

pub(super) fn validate_hello(hello: pb::HelloRequest) -> Result<pb::Device, ErrorCode> {
    if !hello.supported_versions.contains(&VERSION) {
        return Err(ErrorCode::UnsupportedVersion);
    }
    let device = hello.device.ok_or(ErrorCode::InvalidArgument)?;
    if !matches!(
        device.platform(),
        pb::Platform::Android | pb::Platform::WindowsCli | pb::Platform::WindowsDesktop
    ) || !valid_id(&device.device_id)
        || hello.client_version.trim().is_empty()
    {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(device)
}

pub(super) fn close_after_error(context: &RequestContext, code: ErrorCode) -> bool {
    !context.negotiated
        || matches!(
            code,
            ErrorCode::Protocol | ErrorCode::UnsupportedVersion | ErrorCode::SessionReplaced
        )
}
