use super::{pb, Client, CHAT_ID};
pub(super) use crate::attachment::describe;
use crate::attachment::{download, write_new};
use ripple_wire::pb::download_chunk_request::Source;
use std::{io, path::Path};
use tokio::io::AsyncWrite;

impl<W: AsyncWrite + Unpin> Client<W> {
    pub(super) async fn save(&mut self, args: &str) -> io::Result<()> {
        let Some((id, path)) = args
            .split_once(' ')
            .and_then(|(id, path)| {
                Some((id.trim_start_matches('#').parse::<i64>().ok()?, path.trim()))
            })
            .filter(|(_, path)| !path.is_empty())
        else {
            self.chat
                .inform("Usage: /save <message-id> <new-file-path>");
            return Ok(());
        };
        let Some(file) = self
            .chat
            .entries
            .get(&id)
            .and_then(|entry| entry.file.clone())
        else {
            self.chat.inform("No attachment with that message ID.");
            return Ok(());
        };
        let key = pb::MessageKey {
            conversation_id: CHAT_ID,
            message_id: id,
        };
        if let Some(bytes) = self.download(&file, Source::Message(key)).await? {
            if self.chat.entries.contains_key(&id) {
                self.write_download(path, bytes, &format!("attachment #{id}"))
                    .await?;
            }
        }
        Ok(())
    }

    pub(super) async fn photo(&mut self, arg: &str) -> io::Result<()> {
        let Some((who, path)) = arg
            .split_once(' ')
            .filter(|(who, _)| matches!(*who, "me" | "peer"))
        else {
            self.chat.inform("/photo me|peer PATH");
            return Ok(());
        };
        self.refresh_profiles().await?;
        let index = if who == "me" {
            self.chat.me
        } else {
            1 - self.chat.me
        };
        let profile = &self.chat.profiles[index];
        let Some(file) = profile.avatar.clone() else {
            self.chat.inform("暂未设置头像");
            return Ok(());
        };
        if let Some(bytes) = self
            .download(&file, Source::UserId(profile.user_id))
            .await?
        {
            self.write_download(path, bytes, "avatar").await?;
        }
        Ok(())
    }

    async fn write_download(&mut self, path: &str, bytes: Vec<u8>, label: &str) -> io::Result<()> {
        let path = path.trim().trim_matches('"').to_owned();
        let length = bytes.len();
        match tokio::task::spawn_blocking(move || write_new(Path::new(&path), &bytes)).await? {
            Ok(()) => self.chat.inform(format!("Saved {label} ({length} bytes).")),
            Err(error) => self
                .chat
                .inform(format!("Could not create the new file: {error}")),
        }
        Ok(())
    }

    pub(super) async fn download(
        &mut self,
        file: &pb::FileInfo,
        source: Source,
    ) -> io::Result<Option<Vec<u8>>> {
        match download(file, source, async |m, r| self.call(m, r).await).await? {
            Ok(bytes) => Ok(Some(bytes)),
            Err(message) => {
                self.chat.inform(message);
                Ok(None)
            }
        }
    }
}
