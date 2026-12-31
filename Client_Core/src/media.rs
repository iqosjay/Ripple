use super::*;
use crate::chat::{check, nickname, send};
use ring::{
    aead::{Aad, LessSafeKey, Nonce, Tag, UnboundKey, AES_256_GCM},
    rand::{SecureRandom, SystemRandom},
};
use rl::{download_chunk_request::Source, message_body::Content, FileInfo, FilePurpose};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use tokio::io::{AsyncRead, AsyncWrite};
use zeroize::{Zeroize, Zeroizing};

const AVATAR: usize = 1024 * 1024;
const LIMIT: usize = 16 * AVATAR;
const CHUNK: usize = 64 * 1024;
const JPEG: &str = "image/jpeg";
const VIDEO: &str = "video/mp4";
const FILE_AAD: &[u8] = b"Ripple/Layer1/private-file/v1";
const KEY_LEN: usize = 32;
const KEY_NONCE_LEN: usize = KEY_LEN + 12;
pub(crate) const MATERIAL_LEN: usize = KEY_NONCE_LEN + 16;

fn file_cipher(material: &[u8]) -> Result<(LessSafeKey, Nonce)> {
    check(material.len() == MATERIAL_LEN)?;
    let key = UnboundKey::new(&AES_256_GCM, &material[..KEY_LEN]).map_err(|_| Status::Protocol)?;
    let nonce = Nonce::try_assume_unique_for_key(&material[KEY_LEN..KEY_NONCE_LEN])
        .map_err(|_| Status::Protocol)?;
    Ok((LessSafeKey::new(key), nonce))
}

// The key, nonce and detached tag travel exclusively inside the recipient envelope.
// A detached tag also keeps a full-sized attachment within the existing upload limit.
pub(crate) fn seal_file(data: &[u8]) -> Result<(Vec<u8>, Zeroizing<Vec<u8>>)> {
    ensure((1..=LIMIT).contains(&data.len()))?;
    let mut material = Zeroizing::new(vec![0; MATERIAL_LEN]);
    SystemRandom::new()
        .fill(&mut material[..KEY_NONCE_LEN])
        .map_err(|_| Status::Unavailable)?;
    let (key, nonce) = file_cipher(&material)?;
    let mut encrypted = data.to_vec();
    let tag = key
        .seal_in_place_separate_tag(nonce, Aad::from(FILE_AAD), &mut encrypted)
        .map_err(|_| Status::Unavailable)?;
    material[KEY_NONCE_LEN..].copy_from_slice(tag.as_ref());
    Ok((encrypted, material))
}

pub(crate) fn open_file(data: &mut Vec<u8>, material: &[u8]) -> Result<()> {
    check((1..=LIMIT).contains(&data.len()))?;
    let (key, nonce) = file_cipher(material)?;
    let tag = Tag::try_from(&material[KEY_NONCE_LEN..]).map_err(|_| Status::Protocol)?;
    if key
        .open_in_place_separate_tag(nonce, Aad::from(FILE_AAD), tag, data, 0..)
        .is_err()
    {
        data.zeroize();
        return Err(Status::Protocol);
    }
    Ok(())
}

// Local paths and filenames must never enter a chat upload.
fn file_name(mime: &str) -> Option<&'static str> {
    Some(match mime {
        JPEG => "image.jpg",
        VIDEO => "round.mp4",
        "audio/mp4" => "audio.m4a",
        "audio/mpeg" => "audio.mp3",
        "audio/ogg" => "audio.ogg",
        "audio/aac" => "audio.aac",
        "audio/wav" => "audio.wav",
        "audio/flac" => "audio.flac",
        "audio/webm" => "audio.webm",
        "audio/3gpp" => "audio.3gp",
        "audio/opus" => "audio.opus",
        _ => return None,
    })
}
fn descriptor(f: &FileInfo) -> bool {
    valid_uuid(&f.file_id) && (1..=LIMIT as u64).contains(&f.size_bytes) && f.sha256.len() == 32
}

fn inner_file(id: &[u8], data: &[u8], name: &str, mime: &str) -> FileInfo {
    FileInfo {
        file_id: id.to_vec(),
        name: name.into(),
        mime_type: mime.into(),
        size_bytes: data.len() as u64,
        sha256: Sha256::digest(data).to_vec(),
    }
}

/// A single upload attempt, shared by blocking workers and the asynchronous terminal.
/// Retries of a chunk always use the same bytes and declaration.
pub struct ChatUpload<'a> {
    declaration: rl::BeginUploadRequest,
    bytes: Cow<'a, [u8]>,
    private: Option<(FileInfo, Zeroizing<Vec<u8>>)>,
}

impl<'a> ChatUpload<'a> {
    /// Avatar uploads use a public file purpose and never enter a conversation.
    pub fn user_avatar(op: &[u8], data: &'a [u8]) -> Result<Self> {
        Self::prepare(op, data, FilePurpose::UserAvatar, "avatar.jpg", JPEG)
    }

    pub fn new(id: i64, op: &[u8], data: &'a [u8], name: &str, mime: &str) -> Result<Self> {
        ensure(
            id > 0
                && valid_uuid(op)
                && (file_name(mime) == Some(name) || (mime == JPEG && name == "photo.jpg")),
        )?;
        if !is_private_chat(id) {
            return Self::prepare(op, data, FilePurpose::Chat, name, mime);
        }
        let (bytes, material) = seal_file(data)?;
        // A fresh seal changes the digest. Do not reuse an earlier upload's idempotency key.
        let mut upload = Self::prepare(
            &operation(),
            bytes,
            FilePurpose::Chat,
            "sealed.bin",
            "application/octet-stream",
        )?;
        upload.private = Some((inner_file(&[], data, name, mime), material));
        Ok(upload)
    }

    fn prepare(
        op: &[u8],
        data: impl Into<Cow<'a, [u8]>>,
        purpose: FilePurpose,
        name: &str,
        mime: &str,
    ) -> Result<Self> {
        let data = data.into();
        let limit = if purpose == FilePurpose::Chat {
            LIMIT
        } else {
            AVATAR
        };
        ensure(valid_uuid(op) && (1..=limit).contains(&data.len()))?;
        let mut operation_id = op.to_vec();
        operation_id[0] ^= 1;
        Ok(Self {
            declaration: rl::BeginUploadRequest {
                operation_id,
                purpose: purpose as i32,
                name: name.into(),
                mime_type: mime.into(),
                size_bytes: data.len() as u64,
                sha256: Sha256::digest(&data).to_vec(),
            },
            bytes: data,
            private: None,
        })
    }

    pub fn declaration(&self) -> &rl::BeginUploadRequest {
        &self.declaration
    }

    pub fn data(&self) -> &[u8] {
        &self.bytes
    }

    pub fn finish<S: AsyncRead + AsyncWrite + Unpin>(
        self,
        client: &mut AsyncClient<S>,
        file: FileInfo,
    ) -> Result<FileInfo> {
        let wire = &self.declaration;
        check(
            descriptor(&file)
                && file.name == wire.name
                && file.mime_type == wire.mime_type
                && file.size_bytes == wire.size_bytes
                && file.sha256 == wire.sha256,
        )?;
        if let Some((mut inner, material)) = self.private {
            client.remember_file(&file.file_id, material);
            inner.file_id = file.file_id;
            Ok(inner)
        } else {
            Ok(file)
        }
    }
}
pub(crate) fn valid_content(body: &Content) -> bool {
    match body {
        Content::Image(i) => {
            (1..=4096).contains(&i.width)
                && (1..=4096).contains(&i.height)
                && i.image
                    .as_ref()
                    .is_some_and(|f| descriptor(f) && f.mime_type == JPEG)
        }
        Content::Audio(a) => {
            (1..=i64::MAX as u64).contains(&a.duration_ms)
                && a.file.as_ref().is_some_and(|f| {
                    descriptor(f)
                        && f.mime_type.starts_with("audio/")
                        && file_name(&f.mime_type).is_some()
                })
        }
        Content::File(f) => descriptor(f) && f.mime_type == VIDEO && f.name == "round.mp4",
        _ => false,
    }
}
fn profile(value: Option<rl::User>, expected: i32) -> Result<rl::User> {
    let user = value.ok_or(Status::Protocol)?;
    check(user.user_id == expected && valid_card(&user))?;
    Ok(user)
}

pub(crate) fn valid_card(user: &rl::User) -> bool {
    user.revision > 0
        && nickname(&user.nickname)
        && valid_bio(&user.bio)
        && valid_gender(&user.gender)
        && match &user.avatar {
            Some(f) => {
                descriptor(f)
                    && f.file_id == user.avatar_file_id
                    && f.mime_type == JPEG
                    && f.size_bytes <= AVATAR as u64
            }
            None => user.avatar_file_id.is_empty(),
        }
}

impl Client {
    pub fn find_user(&mut self, id: i32) -> Result<rl::User> {
        if id != 1 && id < 10000 {
            return Err(Status::NotFound);
        }
        let input = if self.user_id() == id {
            Input::GetProfile(rl::GetProfileRequest {})
        } else {
            Input::FindUser(rl::FindUserRequest {
                query: Some(rl::find_user_request::Query::UserId(id)),
            })
        };
        match self.call(input)? {
            Output::FindUser(v) => profile(v.user, id),
            Output::GetProfile(v) => profile(v.account.and_then(|a| a.profile), id),
            _ => Err(Status::Protocol),
        }
    }

    pub fn lookup_user(&mut self, input: &str) -> Result<rl::User> {
        let query = lookup(input).ok_or(Status::Invalid)?;
        if let rl::find_user_request::Query::UserId(id) = query {
            return self.find_user(id);
        }
        let Output::FindUser(reply) =
            self.call(Input::FindUser(rl::FindUserRequest { query: Some(query) }))?
        else {
            return Err(Status::Protocol);
        };
        let id = reply.user.as_ref().ok_or(Status::Protocol)?.user_id;
        check(id >= 10000)?;
        profile(reply.user, id)
    }

    pub fn update_profile(
        &mut self,
        op: &[u8],
        name: Option<&str>,
        avatar: Option<&[u8]>,
        bio: Option<&str>,
        gender: Option<&str>,
    ) -> Result<rl::User> {
        if !self.supports_profiles() {
            return Err(Status::Unsupported);
        }
        ensure(
            self.user_id() >= 10000
                && valid_uuid(op)
                && (name.is_some() || avatar.is_some() || bio.is_some() || gender.is_some())
                && bio.is_none_or(valid_bio)
                && gender.is_none_or(valid_gender)
                && name.is_none_or(nickname),
        )?;
        let avatar_file_id = match avatar {
            Some([]) => Some(vec![]),
            Some(data) => Some(self.upload(ChatUpload::user_avatar(op, data)?)?.file_id),
            None => None,
        };
        self.active()?;
        match self.call(Input::UpdateProfile(rl::UpdateProfileRequest {
            operation_id: op.to_vec(),
            nickname: name.map(String::from),
            avatar_file_id,
            bio: bio.map(String::from),
            gender: gender.map(String::from),
        }))? {
            Output::UpdateProfile(v) => profile(v.profile, self.user_id()),
            _ => Err(Status::Protocol),
        }
    }

    fn active(&self) -> Result<()> {
        if self.inner.link.signal.cancelled() {
            Err(Status::Unavailable)
        } else {
            Ok(())
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn send_media(
        &mut self,
        peer: i32,
        op: &[u8],
        data: &[u8],
        mime: &str,
        width: i32,
        height: i32,
        duration_ms: i64,
    ) -> Result<()> {
        let id = room_conversation(self.user_id(), peer);
        let name = file_name(mime).ok_or(Status::Invalid)?;
        ensure(
            id > 0
                && valid_uuid(op)
                && if mime == JPEG {
                    duration_ms == 0 && (1..=4096).contains(&width) && (1..=4096).contains(&height)
                } else {
                    width == 0
                        && height == 0
                        && if mime == VIDEO {
                            duration_ms == 0
                        } else {
                            duration_ms > 0
                        }
                },
        )?;
        self.active()?;
        let f = if let Some(file_id) = self.inner.pending_file_id(id, op) {
            // Rebuild the descriptor for the core's retry hash before reusing a sealed message.
            ensure(valid_uuid(file_id) && (1..=LIMIT).contains(&data.len()))?;
            inner_file(file_id, data, name, mime)
        } else {
            // Skip a potentially large upload when no recipient can open it. The final
            // message still obtains a fresh roster after all chunks have been accepted.
            if is_private_chat(id) {
                self.runtime.block_on(self.inner.check_recipient(peer))?;
            }
            self.upload(ChatUpload::new(id, op, data, name, mime)?)?
        };
        self.active()?;
        let content = match mime {
            JPEG => Content::Image(rl::ImageContent {
                image: Some(f),
                width: width as u32,
                height: height as u32,
                thumbnail: None,
            }),
            VIDEO => Content::File(f),
            _ => Content::Audio(rl::AudioContent {
                file: Some(f),
                duration_ms: duration_ms as u64,
            }),
        };
        match self.call(send(id, op, content))? {
            Output::SendMessage(v) => check(crate::chat::send_result(&v, id)),
            _ => Err(Status::Protocol),
        }
    }

    fn upload(&mut self, upload: ChatUpload<'_>) -> Result<FileInfo> {
        self.active()?;
        let Output::BeginUpload(start) =
            self.call(Input::BeginUpload(upload.declaration().clone()))?
        else {
            return Err(Status::Protocol);
        };
        check(
            valid_uuid(&start.upload_id)
                && start.chunk_bytes == CHUNK as u32
                && start.next_offset <= upload.declaration().size_bytes,
        )?;
        let f = match self.transfer(&start, upload.data()) {
            Ok(f) => f,
            Err(s) => {
                if s == Status::Invalid || self.inner.link.signal.cancelled() {
                    let _ = self.call(Input::CancelUpload(rl::CancelUploadRequest {
                        upload_id: start.upload_id,
                    }));
                }
                return Err(s);
            }
        };
        upload.finish(&mut self.inner, f)
    }

    fn transfer(&mut self, start: &rl::BeginUploadResponse, data: &[u8]) -> Result<FileInfo> {
        let id = &start.upload_id;
        let mut offset = 0;
        let mut query = start.next_offset > 0;
        let mut recovered = false;
        loop {
            self.active()?;
            if query {
                let Output::GetUpload(v) = self.call(Input::GetUpload(rl::GetUploadRequest {
                    upload_id: id.clone(),
                }))?
                else {
                    return Err(Status::Protocol);
                };
                check(v.next_offset <= data.len() as u64)?;
                offset = v.next_offset as usize;
                if let Some(file) = v.completed {
                    check(offset == data.len())?;
                    return Ok(file);
                }
                query = false;
            }
            if offset == data.len() {
                break;
            }
            check(offset.is_multiple_of(CHUNK))?;
            let end = data.len().min(offset + CHUNK);
            let result = self.call(Input::UploadChunk(rl::UploadChunkRequest {
                upload_id: id.clone(),
                offset: offset as u64,
                data: data[offset..end].to_vec(),
            }));
            if self.inner.error_code() == Some(rl::ErrorCode::ChunkOffset) && !recovered {
                query = true;
                recovered = true;
                continue;
            }
            let Output::UploadChunk(v) = result? else {
                return Err(Status::Protocol);
            };
            check(v.next_offset == end as u64)?;
            offset = end;
        }
        let Output::FinishUpload(v) = self.call(Input::FinishUpload(rl::FinishUploadRequest {
            upload_id: id.clone(),
        }))?
        else {
            return Err(Status::Protocol);
        };
        v.file.ok_or(Status::Protocol)
    }

    pub fn download(
        &mut self,
        source: Source,
        file_id: &[u8],
        digest: &[u8],
        size: usize,
    ) -> Result<Vec<u8>> {
        let mut transfer = Download::new(source, file_id, digest, size)?;
        loop {
            if let Some(data) = transfer.advance(self)? {
                return Ok(data);
            }
        }
    }
}

/// A background transfer can yield to user actions between verified RPC chunks.
pub struct Download {
    source: Source,
    file_id: Vec<u8>,
    digest: [u8; 32],
    size: usize,
    data: Vec<u8>,
}

impl Download {
    pub fn new(source: Source, file_id: &[u8], digest: &[u8], size: usize) -> Result<Self> {
        ensure(
            valid_uuid(file_id)
                && (1..=LIMIT).contains(&size)
                && match source {
                    Source::UserId(id) | Source::GroupId(id) => id > 0 && size <= AVATAR,
                    Source::Message(k) => k.message_id > 0 && k.conversation_id > 0,
                },
        )?;
        Ok(Self {
            source,
            file_id: file_id.to_vec(),
            digest: digest.try_into().map_err(|_| Status::Invalid)?,
            size,
            data: Vec::with_capacity(size),
        })
    }

    pub fn advance(&mut self, client: &mut Client) -> Result<Option<Vec<u8>>> {
        client.active()?;
        let response = client.call(self.request()?)?;
        client.active()?;
        self.receive(&client.inner, response)
    }

    fn private_message(&self) -> Option<rl::MessageKey> {
        match self.source {
            Source::Message(key) if is_private_chat(key.conversation_id) => Some(key),
            _ => None,
        }
    }

    /// Keep one RPC per step, including after a restart when the key cache is empty.
    pub fn request(&self) -> Result<Input> {
        ensure(self.size > 0)?;
        if self.data.len() == self.size {
            let key = self.private_message().ok_or(Status::Protocol)?;
            return Ok(Input::GetHistory(rl::GetHistoryRequest {
                conversation_id: key.conversation_id,
                seek: Some(rl::get_history_request::Seek::AroundMessageId(
                    key.message_id,
                )),
                include_media: true,
                pagination: Some(rl::SnapshotPage {
                    page: Some(rl::PageRequest {
                        limit: 1,
                        cursor: vec![],
                    }),
                    ..Default::default()
                }),
            }));
        }
        let count = CHUNK.min(self.size - self.data.len());
        Ok(Input::DownloadChunk(rl::DownloadChunkRequest {
            source: Some(self.source),
            file_id: self.file_id.clone(),
            offset: self.data.len() as u64,
            length: count as u32,
        }))
    }

    pub fn receive<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        client: &AsyncClient<S>,
        response: Output,
    ) -> Result<Option<Vec<u8>>> {
        self.accept(response, |id| client.file_key(id))
    }

    fn check_history(&self, response: Output) -> Result<()> {
        let key = self.private_message().ok_or(Status::Protocol)?;
        let Output::GetHistory(history) = response else {
            return Err(Status::Protocol);
        };
        let body = history
            .messages
            .iter()
            .find(|message| message.key == Some(key))
            .and_then(|message| message.body.as_ref()?.content.as_ref())
            .filter(|content| valid_content(content))
            .ok_or(Status::PermissionDenied)?;
        let file = match body {
            Content::Image(image) if image.thumbnail.is_none() => image.image.as_ref(),
            Content::File(file) => Some(file),
            Content::Audio(audio) => audio.file.as_ref(),
            _ => None,
        };
        check(file.is_some_and(|f| {
            f.file_id == self.file_id && f.size_bytes == self.size as u64 && f.sha256 == self.digest
        }))
    }

    fn accept<'key>(
        &mut self,
        response: Output,
        file_key: impl FnOnce(&[u8]) -> Option<&'key [u8]>,
    ) -> Result<Option<Vec<u8>>> {
        ensure(self.size > 0)?;
        let recovering = self.data.len() == self.size;
        if recovering {
            self.check_history(response)?;
        } else {
            let Output::DownloadChunk(v) = response else {
                return Err(Status::Protocol);
            };
            let count = CHUNK.min(self.size - self.data.len());
            check(
                v.offset == self.data.len() as u64
                    && v.data.len() == count
                    && v.eof == (self.data.len() + count == self.size),
            )?;
            self.data.extend(v.data);
            if !v.eof {
                return Ok(None);
            }
        }
        if self.private_message().is_some() {
            let Some(material) = file_key(&self.file_id) else {
                return if recovering {
                    Err(Status::PermissionDenied)
                } else {
                    Ok(None)
                };
            };
            open_file(&mut self.data, material)?;
        }
        self.size = 0;
        if Sha256::digest(&self.data)[..] != self.digest {
            self.data.zeroize();
            return Err(Status::Protocol);
        }
        Ok(Some(std::mem::take(&mut self.data)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_uploads_hide_type_name_and_digest_but_leave_groups_and_bot_unchanged() {
        let op = operation();
        let plain = b"synthetic attachment";
        for mime in [JPEG, VIDEO, "audio/wav"] {
            let name = file_name(mime).unwrap();
            let upload = |room| ChatUpload::new(room, &op, plain, name, mime).unwrap();
            let room = conversation(10000, 10001);
            let staged = upload(room);
            let wire = staged.declaration();
            assert_eq!(wire.purpose, FilePurpose::Chat as i32);
            assert_eq!(wire.name, "sealed.bin");
            assert_eq!(wire.mime_type, "application/octet-stream");
            assert_eq!(wire.size_bytes as usize, plain.len());
            assert_eq!(staged.data().len(), plain.len());
            assert_ne!(staged.data(), plain);
            assert_eq!(wire.sha256, Sha256::digest(staged.data())[..]);
            let (inner, material) = staged.private.as_ref().unwrap();
            assert_eq!(inner, &inner_file(&[], plain, name, mime));
            assert_eq!(material.len(), 60);
            let resealed = upload(room);
            assert_ne!(resealed.declaration().operation_id, wire.operation_id);
            assert_ne!(resealed.data(), staged.data());
            for clear_room in [conversation(10000, 1), 3000] {
                let clear = upload(clear_room);
                assert!(clear.private.is_none());
                assert_eq!(clear.data(), plain);
                assert_eq!(clear.declaration().mime_type, mime);
                assert_eq!(clear.declaration().sha256, inner.sha256);
            }
        }
    }

    #[test]
    fn private_download_requires_authentication_before_releasing_bytes() {
        let source = Source::Message(rl::MessageKey {
            conversation_id: conversation(10000, 10001),
            message_id: 8,
        });
        let plain = vec![39; CHUNK + 5];
        let (encrypted, material) = seal_file(&plain).unwrap();
        let run = |input: &[u8], key: &[u8], digest: &[u8]| {
            let mut job = Download::new(source, &operation(), digest, input.len()).unwrap();
            let part = |offset: usize, end: usize| {
                Output::DownloadChunk(rl::DownloadChunkResponse {
                    offset: offset as u64,
                    data: input[offset..end].to_vec(),
                    eof: end == input.len(),
                })
            };
            assert!(job
                .accept(part(0, CHUNK), |_| panic!("partial download"))
                .unwrap()
                .is_none());
            job.accept(part(CHUNK, input.len()), |_| Some(key))
        };
        let digest = Sha256::digest(&plain);
        assert!(run(&encrypted, &material, &digest).unwrap().as_ref() == Some(&plain));
        assert!(run(&plain, &material, &digest).is_err());
        assert!(run(&encrypted, &material, &[0; 32]).is_err());
        assert!(run(&encrypted, &material[..59], &digest).is_err());
        let mut wrong = material.clone();
        wrong[59] ^= 1;
        assert!(run(&encrypted, &wrong, &digest).is_err());
    }

    #[test]
    fn missing_material_requests_only_the_source_and_never_returns_raw_bytes() {
        let key = rl::MessageKey {
            conversation_id: conversation(10000, 10001),
            message_id: 88,
        };
        let data = b"test video";
        let file = inner_file(&operation(), data, "round.mp4", VIDEO);
        let (encrypted, material) = seal_file(data).unwrap();
        let transfer = || {
            let mut job = Download::new(
                Source::Message(key),
                &file.file_id,
                &file.sha256,
                data.len(),
            )
            .unwrap();
            let part = Output::DownloadChunk(rl::DownloadChunkResponse {
                offset: 0,
                data: encrypted.clone(),
                eof: true,
            });
            assert_eq!(job.accept(part, |_| None), Ok(None));
            let Input::GetHistory(query) = job.request().unwrap() else {
                panic!()
            };
            assert_eq!(query.conversation_id, key.conversation_id);
            assert!(query.include_media);
            assert_eq!(query.pagination.unwrap().page.unwrap().limit, 1);
            assert_eq!(
                query.seek,
                Some(rl::get_history_request::Seek::AroundMessageId(
                    key.message_id
                ))
            );
            job
        };
        let history = |key, file| {
            Output::GetHistory(rl::GetHistoryResponse {
                messages: vec![rl::ChatMessage {
                    key: Some(key),
                    body: Some(rl::MessageBody {
                        content: Some(Content::File(file)),
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            })
        };
        let other = rl::MessageKey {
            message_id: 87,
            ..key
        };
        assert!(transfer()
            .accept(history(other, file.clone()), |_| Some(&material))
            .is_err());
        let mut wrong = file.clone();
        wrong.mime_type = "application/octet-stream".into();
        assert!(transfer()
            .accept(history(key, wrong), |_| Some(&material))
            .is_err());
        assert_eq!(
            transfer().accept(history(key, file.clone()), |_| None),
            Err(Status::PermissionDenied)
        );
        let bytes = transfer()
            .accept(history(key, file), |_| Some(&material))
            .unwrap()
            .unwrap();
        assert_eq!(bytes, data);
    }

    #[test]
    fn background_download_only_publishes_verified_complete_bytes() {
        let sample = vec![17; CHUNK + 3];
        let push = |transfer: &mut Download, v| {
            transfer.accept(Output::DownloadChunk(v), |_| {
                panic!("avatar requested a file key")
            })
        };
        let create = || {
            Download::new(
                Source::UserId(8),
                &operation(),
                &Sha256::digest(&sample),
                sample.len(),
            )
            .unwrap()
        };
        let chunk = || rl::DownloadChunkResponse {
            offset: 0,
            data: sample[..CHUNK].to_vec(),
            eof: false,
        };
        let mut transfer = create();
        assert_eq!(push(&mut transfer, chunk()), Ok(None));
        assert!(push(&mut transfer, chunk()).is_err());
        let mut last = rl::DownloadChunkResponse {
            offset: CHUNK as u64,
            data: sample[CHUNK..].to_vec(),
            eof: true,
        };
        assert_eq!(
            push(&mut transfer, last.clone()).unwrap().as_ref(),
            Some(&sample)
        );
        let mut transfer = create();
        let mut early = chunk();
        early.eof = true;
        assert!(push(&mut transfer, early).is_err());
        assert_eq!(push(&mut transfer, chunk()), Ok(None));
        last.data[1] ^= 1;
        assert!(push(&mut transfer, last).is_err());
    }
}
