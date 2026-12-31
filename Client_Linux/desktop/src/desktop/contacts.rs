use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use ripple_client_core::rl::{conversation::Peer, download_chunk_request::Source};
use std::path::Path;

pub(super) enum Portrait {
    User(i32, rl::FileInfo),
    Group(i32, Vec<u8>),
}

fn card(user: &rl::User) -> Value {
    json!({"id":user.user_id, "name":user.nickname, "bio":user.bio,"gender":user.gender})
}

fn signed_room(uid: i32, conversation: i64) -> i32 {
    let hi = (conversation >> 32) as i32;
    let lo = conversation as i32;
    if hi == 0 {
        -lo
    } else if hi == uid {
        lo
    } else {
        hi
    }
}

fn applications(c: &mut Client, room: i32) -> Result<Value> {
    if room >= 0 {
        return Err(Status::Invalid);
    }
    let Reply::ListJoinApplications(list) = c.group(
        Method::ListJoinApplications as i32,
        -room,
        &[],
        "",
        &[],
        "",
        &[],
        0,
        0,
    )?
    else {
        return Err(Status::Protocol);
    };
    Ok(Value::Array(
        list.applications
            .iter()
            .filter_map(|a| Some(json!({"id":a.application_id,"user":card(a.applicant.as_ref()?)})))
            .collect(),
    ))
}

fn picture(id: i32, data: &[u8]) {
    emit(json!({"event":"avatar","id":id,"data":STANDARD.encode(data)}));
}

impl Session {
    pub(super) fn invalidate_profiles(&mut self) {
        for (id, _) in self.avatars.drain() {
            picture(id, &[]);
        }
        self.photos.clear();
        self.members.clear();
        self.names.clear();
        self.group_jobs.clear();
        self.tips.clear();
        self.history = chat::History::default();
        if self.home.is_object() {
            self.home["contacts"] = json!([]);
            self.home["rooms"] = json!([]);
            emit(self.home.clone());
        }
    }

    pub(super) fn social(&mut self, c: &mut Client, req: &Request) -> Result<Value> {
        let mut out = json!({});
        match req.op() {
            "profile" => {
                let avatar = req.0["path"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|path| desktop_media::avatar(Path::new(path)))
                    .transpose()?;
                let me = c.find_user(c.user_id())?;
                let changes = |input: &str, original: &str| {
                    req.0[input]
                        .as_str()
                        .map(str::trim)
                        .filter(|text| *text != original)
                };
                let name = changes("name", &me.nickname);
                let bio = changes("bio", &me.bio);
                let gender = changes("gender", &me.gender);
                if name.is_some() || bio.is_some() || gender.is_some() || avatar.is_some() {
                    c.update_profile(&operation(), name, avatar.as_deref(), bio, gender)?;
                }
            }
            "search" => {
                let user = c.lookup_user(req.string("query")?)?;
                return Ok(json!({"user":card(&user)}));
            }
            "request" => {
                c.contacts(
                    Method::RequestContact as i32,
                    req.id()?,
                    &operation(),
                    false,
                )?;
            }
            "decide" => {
                let accept = req.0["accept"].as_bool().ok_or(Status::Invalid)?;
                c.contacts(
                    Method::DecideContact as i32,
                    req.id()?,
                    &operation(),
                    accept,
                )?;
            }
            "create" => {
                let about = req.0["description"].as_str().unwrap_or_default().trim();
                let Reply::CreateGroup(reply) = c.group(
                    Method::CreateGroup as i32,
                    0,
                    &operation(),
                    req.string("name")?.trim(),
                    &[],
                    about,
                    &[],
                    0,
                    0,
                )?
                else {
                    return Err(Status::Protocol);
                };
                out["room"] = json!(-reply.group.ok_or(Status::Protocol)?.group_id);
            }
            "join" => {
                let id = req.int("id")?;
                let Reply::JoinGroup(join) = c.group(
                    Method::JoinGroup as i32,
                    id,
                    &operation(),
                    "",
                    &[],
                    "",
                    &[],
                    0,
                    0,
                )?
                else {
                    return Err(Status::Protocol);
                };
                let pending = join
                    .application
                    .is_some_and(|a| a.state() == rl::JoinState::Pending);
                out["room"] = json!(if pending { 0 } else { -id });
            }
            "applications" => {
                let room = req.int("room")?;
                let entries = applications(c, room)?;
                return Ok(json!({"room":room,"applications":entries}));
            }
            "approve" => {
                let accept = req.0["accept"].as_bool().ok_or(Status::Invalid)?;
                c.group_with(
                    Method::DecideJoin as i32,
                    -req.int("room")?,
                    &operation(),
                    "",
                    &[],
                    "",
                    &[],
                    0,
                    0,
                    ripple_client_core::GroupOptions {
                        decision: Some((req.id()?, accept)),
                        ..Default::default()
                    },
                )?;
            }
            _ => return Err(Status::Invalid),
        }
        self.dirty = true;
        Ok(out)
    }

    fn user_photo(&mut self, user: &rl::User, versions: &mut HashMap<i32, Vec<u8>>) {
        let id = user.user_id;
        if let Some(f) = &user.avatar {
            if self.avatars.get(&id) != Some(&f.file_id) {
                self.photos.push_back(Portrait::User(id, f.clone()));
            }
            versions.insert(id, f.file_id.clone());
        }
    }

    pub(super) fn refresh(&mut self, c: &mut Client, update_tips: bool) -> Result {
        let uid = c.user_id();
        let user = c.find_user(uid)?;
        let Reply::ListContacts(list) = c.contacts(Method::ListContacts as i32, 0, &[], false)?
        else {
            return Err(Status::Protocol);
        };
        let Reply::ListConversations(direct) = c.direct(
            Method::ListConversations as i32,
            0,
            &[],
            "",
            &[],
            &[],
            false,
            0,
            0,
        )?
        else {
            return Err(Status::Protocol);
        };
        let Reply::ListGroups(groups) =
            c.group(Method::ListGroups as i32, 0, &[], "", &[], "", &[], 0, 0)?
        else {
            return Err(Status::Protocol);
        };
        loop {
            let Reply::SyncDialogs(page) = c.dialogs(0, self.revision, None, 0, 0, -2)? else {
                return Err(Status::Protocol);
            };
            for state in page.dialogs {
                self.revision = state.revision;
                self.dialogs
                    .insert(signed_room(uid, state.conversation_id), state);
            }
            if !page.more {
                break;
            }
        }
        // A permission change during a series of RPCs invalidates the earlier answers.
        let changes = c.take_profile_changes();
        if changes.access_changed {
            self.invalidate_profiles();
            self.dirty = true;
            return Ok(());
        }
        self.dirty = !changes.is_empty();
        self.names.clear();
        self.names.insert(uid, user.nickname.clone());
        self.photos.clear();
        let mut jobs = VecDeque::new();
        let mut me = card(&user);
        me["email"] = json!(c.account_email());
        let mut versions = HashMap::new();
        self.user_photo(&user, &mut versions);
        let mut contacts = vec![];
        let mut rooms = vec![];
        let local: std::collections::HashSet<_> = c.delivery_rooms()?.into_iter().collect();
        for contact in list.contacts {
            let peer = contact.peer.as_ref().ok_or(Status::Protocol)?;
            let id = peer.user_id;
            let mut item = card(peer);
            if !contact.remark.is_empty() {
                item["name"] = json!(contact.remark);
            }
            let state = if contact.state() == rl::ContactState::Accepted {
                "friend"
            } else if contact.target_id == uid {
                "incoming"
            } else {
                "outgoing"
            };
            item["state"] = json!(state);
            item["application"] = json!(contact.application_id);
            self.user_photo(peer, &mut versions);
            if state == "friend" {
                let name = item["name"].as_str().unwrap_or_default().to_string();
                self.names.insert(id, name.clone());
                let row = direct
                    .conversations
                    .iter()
                    .find(|r| r.peer == Some(Peer::UserId(id)));
                let tip = row.and_then(|r| r.last_message.as_ref());
                let unread = row.map_or(0, |r| r.unread_count);
                let mut entry = self.room_row(id, &name, tip, unread);
                if local.contains(&id) {
                    if let Some((time, preview)) = chat::outbox::preview(c, id, tip)? {
                        if entry.is_null() {
                            let state = self.dialogs.get(&id);
                            entry = json!({"room":id,"name":name,"draft":"","unread":unread,
                                "pinned":state.is_some_and(|d|d.pinned),
                                "archived":state.is_some_and(|d|d.archived)});
                        }
                        entry["time"] = json!(time);
                        entry["preview"] = json!(preview);
                    }
                }
                if !entry.is_null() {
                    rooms.push(entry);
                }
            }
            contacts.push(item);
        }
        for group in groups.groups {
            let id = -group.group_id;
            self.names.insert(id, group.name.clone());
            if !group.avatar_file_id.is_empty() {
                if self.avatars.get(&id) != Some(&group.avatar_file_id) {
                    self.photos
                        .push_back(Portrait::Group(id, group.avatar_file_id.clone()));
                }
                versions.insert(id, group.avatar_file_id);
            }
            let mut row = self.room_row(
                id,
                &group.name,
                self.tips.get(&id),
                group.unread_count.into(),
            );
            if row.is_null() && group.owner_id == uid && group.pending_count > 0 {
                // A dismissed conversation must not hide approval requests from the owner.
                row = json!({"hidden":true,"room":id,"name":group.name,"draft":""});
            }
            if !row.is_null() {
                row["pending"] = json!(group.pending_count);
                row["owner"] = json!(group.owner_id == uid);
                if group.owner_id == uid && group.pending_count > 0 {
                    // Fetch only the owner's actionable requests, without opening the room or
                    // reporting its messages as read. A removed group must lose its cached list.
                    let previous = self.home["rooms"].as_array().and_then(|rooms| {
                        rooms
                            .iter()
                            .find(|r| r["room"] == id && r["pending"] == group.pending_count)
                    });
                    if let Some(cached) =
                        previous.filter(|r| !update_tips && r["applications"].is_array())
                    {
                        row["applications"] = cached["applications"].clone();
                    } else {
                        match applications(c, id) {
                            Ok(entries) => row["applications"] = entries,
                            Err(Status::PermissionDenied | Status::NotFound) => continue,
                            Err(Status::Unavailable | Status::RateLimited) => {}
                            Err(error) => return Err(error),
                        }
                    }
                }
                row["description"] = json!(group.description);
                rooms.push(row);
            }
            // A draft edit or private message must not reload every unrelated group history.
            if update_tips || self.group_jobs.contains(&id) || !self.tips.contains_key(&id) {
                jobs.push_back(id);
            }
        }
        self.group_jobs = jobs;
        self.tips.retain(|room, _| self.names.contains_key(room));
        self.avatars.retain(|id, version| {
            if versions.get(id) != Some(version) {
                picture(*id, &[]);
                false
            } else {
                true
            }
        });
        if self.room != 0 && !self.names.contains_key(&self.room) {
            emit(json!({"event":"closed","room":self.room}));
            self.close();
        }
        self.home = json!({"event":"home","me":me,"rooms":rooms,"contacts":contacts});
        self.publish();
        Ok(())
    }

    fn room_row(&self, room: i32, name: &str, tip: Option<&rl::ChatMessage>, unread: u64) -> Value {
        let state = self.dialogs.get(&room);
        let draft = state.map_or("", |d| d.draft.as_str());
        let last = tip.and_then(|m| m.key).map_or(0, |k| k.message_id);
        if state.is_some_and(|d| d.hidden_through >= last) && draft.is_empty() {
            return Value::Null;
        }
        json!({"room":room,"name":name,"preview":tip.map_or_else(String::new,chat::summary),
            "time":tip.map_or(0, |m|m.created_at),"unread":unread,"draft":draft,
            "pinned":state.is_some_and(|d|d.pinned),"archived":state.is_some_and(|d|d.archived)})
    }

    pub(super) fn publish(&mut self) {
        if let Some(rows) = self.home["rooms"].as_array_mut() {
            rows.sort_by_key(|r| std::cmp::Reverse((r["pinned"].as_bool(), r["time"].as_i64())));
            emit(self.home.clone());
        }
    }

    pub(super) fn portrait(&mut self, c: &mut Client, photo: Portrait) -> Result {
        let (id, version, bytes) = match photo {
            Portrait::User(id, file) => {
                let data = c.download(
                    Source::UserId(id),
                    &file.file_id,
                    &file.sha256,
                    file.size_bytes as usize,
                )?;
                (id, file.file_id, data)
            }
            Portrait::Group(id, version) => {
                let Reply::GetGroup(response) =
                    c.group(Method::GetGroup as i32, -id, &[], "", &[], "", &[], 0, 0)?
                else {
                    return Err(Status::Protocol);
                };
                if !response.group.is_some_and(|g| g.avatar_file_id == version) {
                    self.dirty = true;
                    return Ok(());
                }
                (id, version, response.avatar_jpeg)
            }
        };
        let changes = c.take_profile_changes();
        if !changes.is_empty() {
            if changes.access_changed {
                self.invalidate_profiles();
            }
            self.dirty = true;
        } else {
            picture(id, &bytes);
            self.avatars.insert(id, version);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_keys_are_relative_to_the_viewer() {
        let id = ripple_client_core::conversation(10001, 10002);
        assert_eq!(signed_room(10001, id), 10002);
        assert_eq!(signed_room(10002, id), 10001);
        assert_eq!(signed_room(10001, 10002), -10002);
    }

    #[test]
    fn hidden_conversations_return_only_after_a_new_message_or_a_draft() {
        let mut s = Session::default();
        let mut msg = rl::ChatMessage {
            key: Some(rl::MessageKey {
                conversation_id: 42,
                message_id: 8,
            }),
            ..Default::default()
        };
        s.dialogs.insert(
            -42,
            rl::DialogState {
                hidden_through: 8,
                ..Default::default()
            },
        );
        assert!(s.room_row(-42, "team", Some(&msg), 0).is_null());
        msg.key.as_mut().unwrap().message_id = 9;
        assert!(!s.room_row(-42, "team", Some(&msg), 1).is_null());
        s.dialogs.get_mut(&-42).unwrap().draft = "draft".into();
        msg.key.as_mut().unwrap().message_id = 8;
        assert_eq!(s.room_row(-42, "team", Some(&msg), 0)["draft"], "draft");
    }
}
