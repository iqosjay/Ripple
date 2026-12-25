//! Authorization and limits shared by delivery, read reporting and deletion.
use std::collections::HashSet;

use ripple_wire::pb::{self, response::Payload as Response, ErrorCode};

use super::Backend;
use crate::{common::valid_id, push, repository::message_state::Action, session::SessionManager};

pub(super) fn validate_ids(ids: &[i64]) -> Result<(), ErrorCode> {
    if !(1..=256).contains(&ids.len()) {
        return Err(ErrorCode::InvalidArgument);
    }
    let mut seen = HashSet::with_capacity(ids.len());
    if ids.iter().any(|&id| id <= 0 || !seen.insert(id)) {
        return Err(ErrorCode::InvalidArgument);
    }
    Ok(())
}

impl Backend {
    fn validate_ids(&self, actor: i32, conversation_id: i64, ids: &[i64]) -> Result<(), ErrorCode> {
        if !self.chat.can_read(actor, conversation_id) {
            return Err(ErrorCode::PermissionDenied);
        }
        validate_ids(ids)
    }

    pub(super) fn delete(
        &self,
        sessions: &SessionManager,
        actor: i32,
        input: pb::DeleteMessagesRequest,
    ) -> Result<Response, ErrorCode> {
        if !valid_id(&input.operation_id) {
            return Err(ErrorCode::InvalidArgument);
        }
        self.validate_ids(actor, input.conversation_id, &input.message_ids)?;
        let (_, positions) =
            self.messages
                .change(actor, &input.message_ids, Action::Delete(&input))?;
        push::publish(sessions, &self.chat, positions);
        Ok(Response::DeleteMessages(pb::DeleteMessagesResponse {
            deleted_message_ids: input.message_ids,
        }))
    }

    pub(super) fn report(
        &self,
        sessions: &SessionManager,
        actor: i32,
        conversation_id: i64,
        ids: &[i64],
        read: bool,
    ) -> Result<Response, ErrorCode> {
        self.validate_ids(actor, conversation_id, ids)?;
        let action = if read {
            Action::Read
        } else {
            Action::Delivered
        };
        let (receipts, positions) = self.messages.change(actor, ids, action)?;
        push::publish(sessions, &self.chat, positions);
        Ok(if read {
            Response::ReportRead(pb::ReportReadResponse { receipts })
        } else {
            Response::ReportDelivered(pb::ReportDeliveredResponse { receipts })
        })
    }

    pub(super) fn readers(
        &self,
        viewer: i32,
        input: pb::ListReadersRequest,
    ) -> Result<Response, ErrorCode> {
        let key = input.key.ok_or(ErrorCode::InvalidArgument)?;
        self.validate_ids(viewer, key.conversation_id, &[key.message_id])?;
        // A private message has at most one reader. No second page token is ever issued.
        if input
            .page
            .is_some_and(|page| !page.cursor.is_empty() || page.limit > 256)
        {
            return Err(ErrorCode::InvalidArgument);
        }
        let (state, _) = self.messages.get(viewer, key.message_id)?;
        if state.author != viewer {
            return Err(ErrorCode::PermissionDenied);
        }
        let mut readers = Vec::new();
        if let Some(read_at) = state.read_at {
            let user = Some(self.profile(state.reader)?);
            readers.push(pb::Reader { user, read_at });
        }
        Ok(Response::ListReaders(pb::ListReadersResponse {
            summary: Some(state.summary()),
            readers,
            page: Some(pb::PageInfo::default()),
        }))
    }
}
