use super::*;
pub(super) use crate::attachment::{load, thumbnail, Upload};
use crate::attachment::{publish, Publication};

impl<W: AsyncWrite + Unpin> Client<W> {
    pub(super) async fn upload(&mut self, path: &str, avatar: bool) -> io::Result<()> {
        match load(path, avatar).await? {
            Ok(item) => self.publish(item).await,
            Err(reason) => {
                self.chat.inform(reason);
                Ok(())
            }
        }
    }

    pub(super) async fn publish(&mut self, item: Upload) -> io::Result<()> {
        match publish(item, async |m, r| self.call(m, r).await).await? {
            Ok(Publication::Avatar(id)) => self.update_profile(None, Some(id)).await,
            Ok(Publication::Message(content)) => self.send_content(content).await,
            Err(error) => self.chat.rejected(error),
        }
    }
}
