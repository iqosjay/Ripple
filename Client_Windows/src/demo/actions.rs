//! Both the interactive console and the redirected line interface use the same RPCs.
use super::*;

impl<W: AsyncWrite + Unpin> Client<W> {
    pub(super) async fn refresh_profiles(&mut self) -> io::Result<()> {
        if self.chat.editable {
            for user in USERS {
                let req = pb::FindUserRequest { user_id: user.id };
                let Response::FindUser(reply) =
                    self.call(Method::FindUser, Request::FindUser(req)).await?
                else {
                    return Err(unexpected());
                };
                self.chat.set_profile(
                    reply
                        .user
                        .filter(|p| p.user_id == user.id)
                        .ok_or_else(unexpected)?,
                )?;
            }
        }
        Ok(())
    }

    pub(super) async fn update_profile(
        &mut self,
        nickname: Option<String>,
        avatar_file_id: Option<Vec<u8>>,
    ) -> io::Result<()> {
        let req = pb::UpdateProfileRequest {
            operation_id: new_id(),
            nickname,
            avatar_file_id,
        };
        match self
            .call(Method::UpdateProfile, Request::UpdateProfile(req))
            .await?
        {
            Response::UpdateProfile(reply) => {
                let user = reply
                    .profile
                    .filter(|u| u.user_id == USERS[self.chat.me].id)
                    .ok_or_else(unexpected)?;
                self.chat.inform(format!("资料已更新 · #{}", user.user_id));
                self.chat.set_profile(user)
            }
            Response::Error(error) => self.chat.rejected(error),
            _ => Err(unexpected()),
        }
    }

    pub(super) async fn read(&mut self, ids: Vec<i64>) -> io::Result<()> {
        if !self.chat.events || ids.is_empty() {
            return Ok(());
        }
        let req = pb::ReportReadRequest {
            conversation_id: CHAT_ID,
            message_ids: ids.clone(),
        };
        match self
            .call(Method::ReportRead, Request::ReportRead(req))
            .await?
        {
            Response::ReportRead(reply) => {
                if reply.receipts.len() != ids.len() {
                    return Err(unexpected());
                }
                for receipt in reply.receipts {
                    let key = receipt.key.ok_or_else(unexpected)?;
                    if key.conversation_id != CHAT_ID
                        || !ids.contains(&key.message_id)
                        || receipt.user_id != USERS[self.chat.me].id
                        || receipt.read_at.is_none()
                    {
                        return Err(unexpected());
                    }
                    if let Some(row) = self.chat.entries.get_mut(&key.message_id) {
                        row.read = true;
                    }
                }
                if !self.chat.interactive {
                    println!("Marked {} read", ids.len());
                }
                Ok(())
            }
            Response::Error(error) if error.code() == pb::ErrorCode::NotFound => {
                self.synchronize().await
            }
            Response::Error(error) => self.chat.rejected(error),
            _ => Err(unexpected()),
        }
    }

    async fn delete(&mut self, id: i64, for_everyone: bool) -> io::Result<()> {
        let Some(entry) = self.chat.entries.get(&id) else {
            self.chat.inform("找不到这条消息");
            return Ok(());
        };
        if for_everyone && !self.chat.own(entry) {
            self.chat.inform("只能撤回自己发送的消息");
            return Ok(());
        }
        let request = pb::DeleteMessagesRequest {
            conversation_id: CHAT_ID,
            operation_id: new_id(),
            message_ids: vec![id],
            for_everyone,
        };
        match self
            .call(Method::DeleteMessages, Request::DeleteMessages(request))
            .await?
        {
            Response::DeleteMessages(reply) if reply.deleted_message_ids == [id] => {
                self.chat.entries.remove(&id);
                self.chat.inform(format!(
                    "#{id} {}",
                    if for_everyone {
                        "已为双方撤回"
                    } else {
                        "已从我的设备和服务器副本删除"
                    }
                ));
                Ok(())
            }
            Response::Error(error) => self.chat.rejected(error),
            _ => Err(unexpected()),
        }
    }

    pub(super) async fn command(&mut self, text: &str) -> io::Result<bool> {
        let (cmd, arg) = text.split_once(' ').unwrap_or((text, ""));
        let arg = arg.trim();
        let id = arg
            .trim_start_matches('#')
            .parse::<i64>()
            .ok()
            .filter(|id| *id > 0);
        match cmd {
            "/quit"=>return Ok(true),
            "/help"=>self.chat.inform("/chats  /contacts  /profile  /nick NAME  /avatar PATH|-  /photo me|peer PATH  /send PATH  /save ID PATH  /read ID  /delete ID  /unsend ID  /quit  //text"),
            "/chats"|"/contacts"|"/profile"=>{
                self.refresh_profiles().await?;
                let peer=self.chat.peer();
                self.chat.inform(format!("{} #{}  ·  {} #{}  ·  {} unread",
                    self.chat.profiles[self.chat.me].nickname, USERS[self.chat.me].id,peer.nickname,peer.user_id,self.chat.unread()));
            }
            "/nick"|"/avatar"|"/photo" if !self.chat.editable =>self.chat.inform("当前服务器不支持编辑资料"),
            "/read"|"/delete"|"/unsend" if !self.chat.events=>self.chat.inform("当前服务器不支持删除和回执"),
            "/nick" if !arg.is_empty()=>self.update_profile(Some(arg.into()),None).await?,
            "/avatar" if arg=="-"=>self.update_profile(None,Some(Vec::new())).await?,
            "/avatar"|"/send" if !arg.is_empty()=>self.upload(arg,cmd=="/avatar").await?,
            "/save"=>self.save(arg).await?,
            "/photo"=>self.photo(arg).await?,
            "/delete"|"/unsend" if id.is_some()=>self.delete(id.unwrap(),cmd=="/unsend").await?,
            "/read" if id.is_some_and(|i|self.chat.entries.get(&i).is_some_and(|e|!self.chat.own(e)))=>self.read(vec![id.unwrap()]).await?,
            _ if text.starts_with('/') && !text.starts_with("//")=>self.chat.inform("命令或参数有误 · /help 查看帮助，// 发送斜杠开头的文本"),
            _=>{
                let text=text.strip_prefix('/').unwrap_or(text);
                if message_text::valid(text,MAX_TEXT_BYTES){self.send(text.into()).await?;}
                else {self.chat.inform("请输入有效内容，最多 4096 个 UTF-8 字节");}
            }
        }
        Ok(false)
    }
}
