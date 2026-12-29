use super::*;
use crate::chat::{check, nickname, send, sent};
use rl::{download_chunk_request::Source, message_body::Content, FileInfo, FilePurpose};
use sha2::{Digest, Sha256};

const AVATAR: usize = 1024 * 1024;
const LIMIT: usize = 16 * AVATAR;
const CHUNK: usize = 64 * 1024;
const JPEG: &str = "image/jpeg";
const VIDEO: &str = "video/mp4";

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
            Some(data) => Some(
                self.upload(op, data, FilePurpose::UserAvatar, "avatar.jpg", JPEG)?
                    .file_id,
            ),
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
        let f = self.upload(op, data, FilePurpose::Chat, name, mime)?;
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
            Output::SendMessage(v) => check(sent(&v, id)),
            _ => Err(Status::Protocol),
        }
    }

    fn upload(
        &mut self,
        op: &[u8],
        data: &[u8],
        purpose: FilePurpose,
        name: &str,
        mime: &str,
    ) -> Result<FileInfo> {
        ensure(
            !data.is_empty()
                && data.len()
                    <= if purpose == FilePurpose::Chat {
                        LIMIT
                    } else {
                        AVATAR
                    },
        )?;
        self.active()?;
        let digest = Sha256::digest(data).to_vec();
        // Keep the idempotency key compatible with in-flight Android uploads.
        let mut operation_id = op.to_vec();
        operation_id[0] ^= 1;
        let Output::BeginUpload(start) = self.call(Input::BeginUpload(rl::BeginUploadRequest {
            operation_id,
            purpose: purpose as i32,
            name: name.into(),
            mime_type: mime.into(),
            size_bytes: data.len() as u64,
            sha256: digest.clone(),
        }))?
        else {
            return Err(Status::Protocol);
        };
        check(
            valid_uuid(&start.upload_id)
                && start.chunk_bytes == CHUNK as u32
                && start.next_offset <= data.len() as u64,
        )?;
        let f = match self.transfer(&start, data) {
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
        check(
            descriptor(&f)
                && f.name == name
                && f.mime_type == mime
                && f.size_bytes == data.len() as u64
                && f.sha256 == digest,
        )?;
        Ok(f)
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
        ensure(self.data.len() < self.size)?;
        let count = CHUNK.min(self.size - self.data.len());
        let Output::DownloadChunk(v) =
            client.call(Input::DownloadChunk(rl::DownloadChunkRequest {
                source: Some(self.source),
                file_id: self.file_id.clone(),
                offset: self.data.len() as u64,
                length: count as u32,
            }))?
        else {
            return Err(Status::Protocol);
        };
        client.active()?;
        self.accept(v, count)
    }

    fn accept(&mut self, v: rl::DownloadChunkResponse, count: usize) -> Result<Option<Vec<u8>>> {
        check(
            v.offset == self.data.len() as u64
                && v.data.len() == count
                && v.eof == (self.data.len() + count == self.size),
        )?;
        self.data.extend(v.data);
        if !v.eof {
            return Ok(None);
        }
        check(Sha256::digest(&self.data)[..] == self.digest)?;
        self.size = 0;
        Ok(Some(std::mem::take(&mut self.data)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_download_only_publishes_verified_complete_bytes() {
        let sample = vec![17; CHUNK + 3];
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
        assert_eq!(transfer.accept(chunk(), CHUNK), Ok(None));
        assert!(transfer.accept(chunk(), CHUNK).is_err());
        let mut last = rl::DownloadChunkResponse {
            offset: CHUNK as u64,
            data: sample[CHUNK..].to_vec(),
            eof: true,
        };
        assert_eq!(
            transfer.accept(last.clone(), 3).unwrap().as_ref(),
            Some(&sample)
        );
        let mut transfer = create();
        let mut early = chunk();
        early.eof = true;
        assert!(transfer.accept(early, CHUNK).is_err());
        assert_eq!(transfer.accept(chunk(), CHUNK), Ok(None));
        last.data[1] ^= 1;
        assert!(transfer.accept(last, 3).is_err());
    }
}
