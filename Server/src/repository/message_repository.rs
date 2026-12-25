use super::{
    memory_messages::MemoryMessages,
    message_state::{Action, MessageState},
    mysql_messages::MysqlMessages,
};
use crate::service::conversation_service::PrivateChat;
use ripple_wire::pb::{self, ErrorCode};
use std::{io, sync::RwLock};

// Positions follow the sorted account IDs in PrivateChat::members.
pub(crate) type Positions = [usize; 2];

pub(crate) struct MessageRepository(Storage);

enum Storage {
    Memory(RwLock<MemoryMessages>),
    Mysql(MysqlMessages),
}

impl MessageRepository {
    pub(crate) fn memory(chat: PrivateChat) -> Self {
        Self(Storage::Memory(RwLock::new(MemoryMessages::new(chat))))
    }

    pub(crate) fn mysql(pool: mysql::Pool, chat: PrivateChat) -> io::Result<Self> {
        Ok(Self(Storage::Mysql(MysqlMessages::new(pool, chat)?)))
    }

    pub(crate) fn friends(pool: mysql::Pool, chat: PrivateChat) -> Self {
        Self(Storage::Mysql(MysqlMessages::friends(pool, chat)))
    }

    pub(crate) fn persistent(&self) -> bool {
        matches!(self.0, Storage::Mysql(_))
    }

    pub(crate) fn latest(&self) -> Result<Positions, ErrorCode> {
        match &self.0 {
            Storage::Memory(store) => Ok(store.read().map_err(|_| ErrorCode::Internal)?.latest()),
            Storage::Mysql(store) => store.latest(),
        }
    }

    pub(crate) fn range(
        &self,
        viewer: i32,
        after: usize,
        limit: usize,
    ) -> Result<(usize, Vec<pb::SyncEvent>), ErrorCode> {
        match &self.0 {
            Storage::Memory(store) => store
                .read()
                .map_err(|_| ErrorCode::Internal)?
                .range(viewer, after, limit),
            Storage::Mysql(store) => store.range(viewer, after, limit),
        }
    }

    pub(crate) fn get(
        &self,
        viewer: i32,
        id: i64,
    ) -> Result<(MessageState, pb::MessageBody), ErrorCode> {
        match &self.0 {
            Storage::Memory(store) => store
                .read()
                .map_err(|_| ErrorCode::Internal)?
                .get(viewer, id),
            Storage::Mysql(store) => store.get(viewer, id),
        }
    }

    pub(crate) fn append(
        &self,
        sender: i32,
        input: pb::SendMessageRequest,
    ) -> Result<(pb::SendMessageResponse, Positions), ErrorCode> {
        match &self.0 {
            Storage::Memory(store) => store
                .write()
                .map_err(|_| ErrorCode::Internal)?
                .append(sender, input),
            Storage::Mysql(store) => store.append(sender, input),
        }
    }

    pub(crate) fn change(
        &self,
        actor: i32,
        ids: &[i64],
        action: Action<'_>,
    ) -> Result<(Vec<pb::Receipt>, Positions), ErrorCode> {
        match &self.0 {
            Storage::Memory(store) => store
                .write()
                .map_err(|_| ErrorCode::Internal)?
                .change(actor, ids, action),
            Storage::Mysql(store) => store.change(actor, ids, action),
        }
    }
}
