use std::io;

use crate::pb::{frame::Packet, request, response, Frame, Method, PacketType};

// Both oneofs are generated from frame.proto. Exhaustive matches make adding
// a method to only one side a build error instead of a silent dispatch bug.
macro_rules! rpc_pairs {
    ($($name:ident),+ $(,)?) => {
        pub fn request_method(value: &request::Payload) -> Method {
            match value {
                $(request::Payload::$name(_) => Method::$name,)+
            }
        }

        fn response_matches(value: &response::Payload, method: i32) -> bool {
            match value {
                response::Payload::Error(error) => method > 0 && error.code > 0,
                $(response::Payload::$name(_) => method == Method::$name as i32,)+
            }
        }
    };
}

rpc_pairs! {
    Hello,
    ResumeSession,
    RefreshSession,
    Logout,
    Register,
    PasswordLogin,
    RegistrationCode,
    GetProfile,
    UpdateProfile,
    FindUser,
    ListContacts,
    RequestContact,
    DecideContact,
    RemoveContact,
    SetContactRemark,
    CreateGroup,
    GetGroup,
    ListGroups,
    ListMembers,
    JoinGroup,
    ListJoinApplications,
    DecideJoin,
    LeaveGroup,
    DissolveGroup,
    UpdateGroup,
    ListConversations,
    SetMute,
    SyncDialogs,
    SendMessage,
    GetHistory,
    DeleteMessages,
    ClearPrivateHistory,
    ReportDelivered,
    ReportRead,
    ListReaders,
    BeginUpload,
    UploadChunk,
    GetUpload,
    FinishUpload,
    CancelUpload,
    DownloadChunk,
    BeginSnapshot,
    GetUpdates,
    StartCall,
    ChangeCall,
    SendSignal,
    WatchCalls,
}

pub(crate) fn validate(frame: &Frame) -> io::Result<()> {
    let kind = PacketType::try_from(frame.r#type).ok();
    let has_id = frame.request_id != 0;
    let method = frame.method;
    let valid = match (kind, frame.packet.as_ref()) {
        (Some(PacketType::Request), Some(Packet::Request(request))) if has_id => {
            match request.payload.as_ref() {
                Some(payload) => request_method(payload) as i32 == method,
                // A newer client can send an unknown oneof. Let the server
                // reply UNSUPPORTED_METHOD without interpreting the payload.
                None => method > 0 && Method::try_from(method).is_err(),
            }
        }
        (Some(PacketType::Response), Some(Packet::Response(response))) if has_id => response
            .payload
            .as_ref()
            .is_some_and(|payload| response_matches(payload, method)),
        (Some(PacketType::Event), Some(Packet::Event(event))) => {
            !has_id && method == 0 && event.payload.is_some()
        }
        (Some(PacketType::Ping), Some(Packet::Ping(_)))
        | (Some(PacketType::Pong), Some(Packet::Pong(_))) => has_id && method == 0,
        _ => false,
    };

    if valid {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "inconsistent RPC envelope",
        ))
    }
}
