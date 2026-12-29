//! Profile edits stay local until explicit confirmation. Their editor never owns a chat draft.
use super::*;
use crate::{attachment, language};
use ripple_client_core::{valid_bio, valid_gender, valid_nickname, ChatUpload};
use std::path::PathBuf;

mod crop;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Nickname,
    Bio,
    Gender,
    Photo,
}

const FIELDS: [Field; 4] = [Field::Nickname, Field::Bio, Field::Gender, Field::Photo];
pub(super) const COUNT: usize = FIELDS.len();

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Nickname => t::nickname(),
            Self::Bio => t::bio(),
            Self::Gender => t::gender(),
            Self::Photo => t::avatar(),
        }
    }

    fn value(self, home: &Home) -> &str {
        match self {
            Self::Nickname => &home.name,
            Self::Bio => &home.bio,
            Self::Gender => &home.gender,
            Self::Photo => "",
        }
    }

    fn limit(self) -> usize {
        match self {
            Self::Nickname | Self::Gender => 32,
            Self::Bio => 140,
            Self::Photo => 4096,
        }
    }

    fn patch(self, raw: &str) -> Result<rl::UpdateProfileRequest, &'static str> {
        let mut patch = rl::UpdateProfileRequest {
            operation_id: operation(),
            ..Default::default()
        };
        let value = raw.trim();
        match self {
            Self::Nickname if valid_nickname(value) => patch.nickname = Some(value.into()),
            Self::Nickname => return Err(t::name_error()),
            Self::Bio if valid_bio(value) => patch.bio = Some(value.into()),
            Self::Gender if valid_gender(value) => patch.gender = Some(value.into()),
            _ => return Err(t::too_long()),
        }
        Ok(patch)
    }
}

pub(super) fn draw(p: &mut Canvas, home: &Home, index: usize) -> io::Result<()> {
    p.line(3, SKY, BG, t::profile())?;
    for (i, field) in FIELDS.iter().copied().enumerate() {
        let picked = index == i;
        let value = match field {
            Field::Photo => t::change_avatar(),
            _ if field.value(home).is_empty() => t::unset(),
            _ => field.value(home),
        };
        let mark = if picked { "›" } else { " " };
        let bg = if picked { PICK } else { BG };
        let row = 5 + i as u16;
        p.line(
            row,
            if picked { MINT } else { MUTED },
            bg,
            &format!("{mark} {} ", field.label()),
        )?;
        let x = 20;
        p.label(
            x,
            row,
            INK,
            bg,
            crate::console::fit(value, usize::from(p.width - x - 3)),
        )?;
        p.label(p.width - 2, row, SKY, bg, "›")?;
    }
    p.line(10, MUTED, BG, &format!("ID  @{}", home.uid))?;
    p.line(11, MUTED, BG, &format!("{}  {}", t::email(), home.email))?;
    if !home.notice.is_empty() {
        p.line(p.height - 2, WARN, BG, &home.notice)?;
    }
    p.line(p.height - 1, MUTED, PANEL, t::select_field())
}

pub(super) fn languages(p: &mut Canvas, index: usize, notice: &str) -> io::Result<()> {
    p.line(
        3,
        SKY,
        BG,
        &format!("{}   /   {}", t::settings(), t::language()),
    )?;
    for i in 0..language::TAGS.len() {
        let mark = if i == language::selected() {
            "✓"
        } else {
            " "
        };
        let bg = if i == index { PICK } else { BG };
        let pointer = if i == index { "›" } else { " " };
        let fg = if i == language::selected() { MINT } else { INK };
        p.line(
            5 + i as u16,
            fg,
            bg,
            &format!("{pointer} {mark}   {}", language::name(i)),
        )?;
    }
    p.line(p.height - 2, WARN, BG, notice)?;
    p.line(p.height - 1, MUTED, PANEL, t::select_language())
}

enum Content {
    Text(Editor),
    Crop(crop::Crop),
}

pub(super) struct Dialog {
    field: Field,
    content: Content,
    error: String,
}

fn confirm(event: &Event) -> bool {
    matches!(event, Event::Key(k) if k.kind == KeyEventKind::Press && k.code == Key::Enter && k.modifiers.is_empty())
}

impl Dialog {
    pub(super) fn new(index: usize, home: &Home) -> Self {
        let field = FIELDS[index];
        Self {
            field,
            content: Content::Text(Editor::from(field.value(home))),
            error: String::new(),
        }
    }

    pub(super) fn progress(&mut self, event: &Event) -> bool {
        if !confirm(event) {
            return false;
        }
        self.error = match self.content {
            Content::Crop(_) => t::uploading(),
            Content::Text(_) if self.field == Field::Photo => t::wait_photo(),
            _ => t::saving(),
        }
        .into();
        true
    }

    pub(super) fn draw(&self, p: &mut Canvas) -> io::Result<()> {
        let crop = matches!(self.content, Content::Crop(_));
        let w = (p.width - 2).min(if crop { 80 } else { 62 });
        let h = if crop { (p.height - 2).min(32) } else { 10 };
        let top = (p.height - h) / 2;
        p.pane((p.width - w) / 2, w, |p| {
            let line = "─".repeat(usize::from(w - 2));
            p.line(top + h, MUTED, BG, "")?;
            p.label(0, top, MINT, PANEL, &format!("╭{line}╮"))?;
            for row in 1..h - 1 {
                p.line(top + row, MUTED, PANEL, "")?;
                p.label(0, top + row, MINT, PANEL, "│")?;
                p.label(w - 1, top + row, MINT, PANEL, "│")?;
            }
            p.label(0, top + h - 1, MINT, PANEL, &format!("╰{line}╯"))?;
            p.pane(1, w - 2, |p| {
                let title = if crop {
                    t::crop().to_owned()
                } else {
                    format!("{} · {}", t::edit(), self.field.label())
                };
                p.line(top + 1, MINT, PANEL, &title)?;
                let hint = match &self.content {
                    Content::Text(edit) => {
                        let path = self.field == Field::Photo;
                        let label = if path {
                            t::file_path().to_owned()
                        } else {
                            format!(
                                "{}  ·  {}/{}",
                                t::public(),
                                edit.text.chars().count(),
                                self.field.limit()
                            )
                        };
                        p.line(top + 2, MUTED, PANEL, &label)?;
                        p.line(top + 3, SKY, BG, "")?;
                        p.editor_at(edit, top + 4, "›")?;
                        p.line(top + 5, SKY, BG, "")?;
                        #[cfg(windows)]
                        let clear = if path { t::browse() } else { t::clear() };
                        #[cfg(target_os = "linux")]
                        let clear = t::clear();
                        p.line(top + 6, SKY, PANEL, clear)?;
                        if path {
                            t::open_photo()
                        } else {
                            t::save()
                        }
                    }
                    Content::Crop(photo) => {
                        photo.draw(p, top + 2, h - 7)?;
                        p.line(top + h - 4, SKY, PANEL, t::move_crop())?;
                        t::crop_confirm()
                    }
                };
                if crop && self.error.is_empty() {
                    p.line(top + h - 3, MUTED, PANEL, "Shift + ←↑↓→   1 px")?;
                } else {
                    p.line(top + h - 3, WARN, PANEL, &self.error)?;
                }
                p.line(top + h - 2, INK, PANEL, hint)
            })
        })
    }

    fn change_text(&mut self, event: Event) {
        let Content::Text(edit) = &mut self.content else {
            return;
        };
        let invalid = |c: char| {
            c.is_control()
                || matches!(c,'\u{061c}'|'\u{200e}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{206f}')
        };
        match event {
            Event::Paste(text) if text.chars().any(invalid) => self.error = t::single_line().into(),
            Event::Paste(text) if edit.text.len() + text.len() > 4096 => {
                self.error = t::too_long().into()
            }
            Event::Paste(text) => edit.insert(&text),
            Event::Key(k) if k.code == Key::Char('j') && k.modifiers.contains(Mods::CONTROL) => {}
            Event::Key(k) if matches!(k.code, Key::Char(c) if invalid(c)) => {
                self.error = t::single_line().into()
            }
            Event::Key(k) if k.code != Key::Enter => edit.key(k),
            _ => {}
        }
    }

    async fn open_photo(&mut self, path: PathBuf) -> io::Result<()> {
        match tokio::task::spawn_blocking(move || crop::Crop::load(&path)).await? {
            Ok(photo) => self.content = Content::Crop(photo),
            Err(reason) => self.error = reason.into(),
        }
        Ok(())
    }

    pub(super) async fn handle<S: AsyncRead + AsyncWrite + Unpin>(
        &mut self,
        event: Event,
        home: &mut Home,
        client: &mut Client<'_, S>,
        vault: &mut Vault,
    ) -> io::Result<bool> {
        self.error.clear();
        let confirm = confirm(&event);
        if matches!(&event, Event::Key(k) if k.code == Key::Esc) {
            return Ok(true);
        }
        let patch = match &mut self.content {
            Content::Text(edit) => {
                #[cfg(windows)]
                if self.field == Field::Photo
                    && matches!(&event, Event::Key(k) if k.code == Key::F(6) && k.kind == KeyEventKind::Press)
                {
                    if let Some(path) = client.dialog(crate::viewer::pick_photo).await? {
                        self.open_photo(path.into()).await?;
                    }
                    return Ok(false);
                }
                if !confirm {
                    self.change_text(event);
                    return Ok(false);
                }
                if self.field == Field::Photo {
                    let raw = edit.text.trim();
                    let path = raw
                        .strip_prefix('"')
                        .and_then(|s| s.strip_suffix('"'))
                        .or_else(|| raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
                        .unwrap_or(raw)
                        .to_owned();
                    if path.is_empty() {
                        self.error = t::file_path().into();
                    } else {
                        self.open_photo(path.into()).await?;
                    }
                    return Ok(false);
                }
                let patch = match self.field.patch(&edit.text) {
                    Ok(p) => p,
                    Err(reason) => {
                        self.error = reason.into();
                        return Ok(false);
                    }
                };
                if edit.text.trim() == self.field.value(home) {
                    return Ok(true);
                }
                patch
            }
            Content::Crop(photo) => {
                if !confirm {
                    if let Event::Key(k) = event {
                        photo.adjust(k);
                    }
                    return Ok(false);
                }
                let jpeg = match photo.export().await? {
                    Ok(data) => data,
                    Err(reason) => {
                        self.error = reason.into();
                        return Ok(false);
                    }
                };
                let op = operation();
                let upload = ChatUpload::user_avatar(&op, &jpeg).map_err(connection_error)?;
                let file = match attachment::publish(&upload, async |payload| {
                    client.authorized(vault, payload).await
                })
                .await?
                {
                    Ok(file) => upload.finish(client.core, file).map_err(connection_error)?,
                    Err(e) => {
                        self.error = home::message(&e);
                        return Ok(false);
                    }
                };
                rl::UpdateProfileRequest {
                    operation_id: op,
                    avatar_file_id: Some(file.file_id),
                    ..Default::default()
                }
            }
        };
        let ok = home.save_profile(client, vault, patch).await?;
        if !ok {
            self.error = std::mem::take(&mut home.notice);
        }
        Ok(ok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_changes_only_the_selected_field_and_supports_clearing() {
        let request = Field::Nickname.patch("   测试  ").unwrap();
        assert_eq!(request.nickname.as_deref(), Some("测试"));
        assert!(
            request.bio.is_none() && request.gender.is_none() && request.avatar_file_id.is_none()
        );
        let cleared = Field::Bio.patch(" ").unwrap();
        assert_eq!(cleared.bio.as_deref(), Some(""));
        assert!(cleared.nickname.is_none() && cleared.gender.is_none());
        assert!(Field::Nickname.patch("   ").is_err());
        assert!(Field::Bio.patch(&"界".repeat(141)).is_err());
        assert!(Field::Gender.patch(&"x".repeat(33)).is_err());
    }

    #[test]
    fn unsafe_pastes_leave_the_previous_field_value_intact() {
        let mut dialog = Dialog {
            field: Field::Bio,
            content: Content::Text(Editor::from("kept")),
            error: String::new(),
        };
        for value in ["one\ntwo", "\u{1b}[0m", "\u{202e}text", &"a".repeat(4097)] {
            dialog.error.clear();
            dialog.change_text(Event::Paste(value.into()));
            assert!(!dialog.error.is_empty());
            assert!(matches!(&dialog.content, Content::Text(edit) if edit.text == "kept"));
        }
    }
}
