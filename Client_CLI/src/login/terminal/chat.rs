//! The selected room is fixed while editing, even when incoming events reorder the lists.
use super::*;
use crate::console::{clock, wrap};
use time::UtcOffset;
use tokio::time::sleep_until;

mod activity;

#[cfg(target_os = "linux")]
mod attachment_prompt;
#[cfg(target_os = "linux")]
use attachment_prompt::{Choice, Prompt};

const IDLE: Duration = Duration::from_millis(1100);

#[derive(Default)]
struct Attachments {
    selected: Option<i64>,
    #[cfg(target_os = "linux")]
    prompt: Option<Prompt>,
}

fn edited(home: &mut Home, room: i32, editor: &Editor, deadline: &mut Option<Instant>) {
    if editor.text != home.drafts.text(room) {
        home.edit_draft(room, &editor.text);
        *deadline = home.drafts.dirty(room).then(|| {
            let now = Instant::now();
            if editor.text.is_empty() {
                now
            } else {
                now + IDLE
            }
        });
    }
}

fn draw(
    home: &Home,
    edit: &Editor,
    skip: &mut usize,
    attachments: &Attachments,
    activity: &str,
) -> io::Result<(Vec<i64>, bool)> {
    let selected = attachments.selected;
    let (w, h) = terminal::size()?;
    let mut p = Canvas::new(w, h);
    let mut ids = vec![];
    let mut top = false;
    if p.begin()? {
        let peer = home.direct.peer;
        let encryption = if peer > 1 {
            "端到端加密"
        } else {
            "非端到端加密"
        };
        let name = if peer < 0 {
            &home
                .groups
                .iter()
                .find(|g| g.group_id == -peer)
                .ok_or_else(unexpected)?
                .name
        } else {
            &home
                .contacts
                .iter()
                .find(|c| c.id == peer)
                .ok_or_else(unexpected)?
                .nickname
        };
        p.line(
            0,
            MINT,
            PANEL,
            &format!("Ripple   /   {name}     #{}   ·   {encryption}", peer.abs()),
        )?;
        if !activity.is_empty() {
            p.line(1, MINT, BG, activity)?;
        }
        let zone = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
        let mut lines = vec![];
        let mut target = None;
        for row in &home.direct.rows {
            let active = selected == Some(row.id);
            if active {
                target = Some(lines.len());
            }
            let own = row.sender == home.uid;
            let sender;
            let by = if own {
                "我"
            } else if peer < 0 {
                sender = format!("#{}", row.sender);
                &sender
            } else {
                name.as_str()
            };
            let tick = match (own, row.read) {
                (true, true) => "已读",
                (true, false) => "已发送",
                _ => "",
            };
            lines.push((
                None,
                if active {
                    INK
                } else if own {
                    MINT
                } else {
                    SKY
                },
                format!(
                    "{}{by}   {}  {tick}",
                    if active { "▶ " } else { "" },
                    clock(row.time, zone)
                ),
            ));
            let mark = (!own && !row.read).then_some(row.id);
            for part in wrap(&row.text, usize::from(p.width - 6)) {
                lines.push((mark, INK, format!("  {part}")));
            }
        }
        if lines.is_empty() {
            p.line(3, MUTED, BG, "还没有消息，输入文字开始聊天。")?;
        }
        let count = usize::from(h - 6);
        if let Some(index) = target {
            let end = lines.len().saturating_sub(*skip);
            if index < end.saturating_sub(count) || index + 1 >= end {
                *skip = lines.len().saturating_sub(index + count);
            }
        }
        *skip = (*skip).min(lines.len().saturating_sub(count));
        let end = lines.len() - *skip;
        let start = end.saturating_sub(count);
        top = start == 0;
        let receipt_limit = if peer < 0 { 64 } else { 256 };
        for (i, (id, color, line)) in lines[start..end].iter().enumerate() {
            if let Some(id) = *id {
                if ids.last() != Some(&id) && ids.len() < receipt_limit {
                    ids.push(id)
                }
            }
            let highlighted =
                target.is_some_and(|index| (index..=index + 1).contains(&(start + i)));
            p.line(
                i as u16 + 2,
                *color,
                if highlighted { PICK } else { BG },
                line,
            )?;
        }
        #[cfg(target_os = "linux")]
        if let Some(prompt) = &attachments.prompt {
            prompt.draw(&mut p, &home.notice)?;
            p.flush()?;
            return Ok((ids, top));
        }
        p.input(edit)?;
        if !home.notice.is_empty() {
            p.line(h - 2, WARN, BG, &home.notice)?;
        } else if home.drafts.dirty(peer) {
            p.line(h - 2, MUTED, BG, "草稿待同步")?;
        } else if !edit.text.is_empty() {
            p.line(h - 2, MINT, BG, "草稿已同步    Ctrl+U 清空")?;
        }
        p.line(
            h - 1,
            MUTED,
            PANEL,
            if selected.is_some() && cfg!(target_os = "linux") {
                "↑↓ 选择   Enter 预览   S 另存   Esc 返回"
            } else if selected.is_some() {
                "↑↓ 选择附件   Enter 打开   Esc 返回输入"
            } else if peer < 0 {
                "Enter 发送    Ctrl+J 换行    Esc 返回"
            } else {
                "Enter 发送   Ctrl+O 附件   F6 打开附件   Ctrl+J 换行   Esc 返回"
            },
        )?;
    }
    p.flush()?;
    Ok((ids, top))
}

pub(super) async fn run<S: AsyncRead + AsyncWrite + Unpin>(
    client: &mut Client<'_, S>,
    vault: &mut Vault,
    home: &mut Home,
    peer: i32,
    input: &mut tokio::sync::mpsc::Receiver<io::Result<Event>>,
) -> io::Result<bool> {
    home.notice.clear();
    home.open(client, vault, peer).await?;
    let mut editor = Editor::with_limit(home.drafts.text(peer), drafts::MAX_DRAFT_BYTES);
    let mut deadline = home.drafts.dirty(peer).then(Instant::now);
    let mut quit = false;
    let mut focus = true;
    let mut skip = 0usize;
    let mut attachments = Attachments::default();
    let mut feedback = activity::Feedback::default();
    let mut timer = interval_at(Instant::now() + client.heartbeat, client.heartbeat);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    while home.direct.peer == peer {
        if client.inbox_dirty {
            client.inbox_dirty = false;
            home.pull_drafts(client, vault).await?;
            home.history(client, vault, false).await?;
            if home.direct.peer != peer {
                break;
            }
        }
        if editor.text != home.drafts.text(peer) {
            editor = Editor::with_limit(home.drafts.text(peer), drafts::MAX_DRAFT_BYTES);
        }
        if !home.drafts.dirty(peer) {
            deadline = None;
        }
        if attachments
            .selected
            .is_some_and(|id| home.attachment(id).is_none())
        {
            attachments.selected = None;
        }
        let selected = attachments.selected;
        let activity = feedback.label(home, client.core.take_chat_actions(), peer);
        let (visible, top) = draw(home, &editor, &mut skip, &attachments, activity)?;
        if feedback.publish(client, vault, peer).await? {
            continue;
        }
        if focus && !visible.is_empty() {
            home.read_visible(client, vault, visible).await?;
            if feedback.label(home, client.core.take_chat_actions(), peer) != activity {
                continue;
            }
        }
        let feedback_deadline = feedback.deadline();
        tokio::select! {
            _ = sleep_until(feedback_deadline.unwrap_or_else(Instant::now)), if feedback_deadline.is_some() => {}
            _ = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                home.save_draft(client, vault, peer).await?;
                deadline = home.drafts.dirty(peer).then(|| Instant::now() + Duration::from_secs(30));
            }
            result = client.receive_event() => {
                result?;
                continue;
            }
            _=timer.tick()=>{client.ping().await?;client.inbox_dirty=true;}
            event=input.recv()=> match event.ok_or(io::ErrorKind::UnexpectedEof)?? {
                Event::FocusLost=>{
                    focus=false;
                    feedback.stop(client, vault, peer).await?;
                    home.save_draft(client, vault, peer).await?;
                    deadline = home.drafts.dirty(peer).then(|| Instant::now() + Duration::from_secs(30));
                }
                Event::FocusGained=>{
                    focus=true;
                    client.inbox_dirty=true;
                }
                #[cfg(target_os = "linux")]
                Event::Paste(text) if attachments.prompt.is_some()=>{
                    if let Some(prompt) = &mut attachments.prompt {
                        prompt.paste(&text, &mut home.notice);
                    }
                }
                Event::Paste(text) if selected.is_none()=>{
                    editor.insert(&text.replace("\r\n","\n"));
                    if editor.text != home.drafts.text(peer) {
                        feedback.edit(peer, editor.text.is_empty(), focus);
                    }
                    edited(home, peer, &editor, &mut deadline);
                }
                Event::Key(key) if key.kind!=KeyEventKind::Release=>{
                    home.notice.clear();
                    match key.code {
                        Key::F(10)=>{quit=true;break;},
                        Key::Char('c') if key.modifiers.contains(Mods::CONTROL)=>{quit=true;break;},
                        #[cfg(target_os = "linux")]
                        _ if attachments.prompt.is_some() => {
                            let choice = attachments.prompt.as_mut().and_then(|p| p.key(key, home));
                            match choice {
                                Some(Choice::Upload(path)) => {
                                    home.attach(client, vault, &path).await?;
                                    if home.notice.is_empty() {
                                        attachments = Attachments::default();
                                        skip = 0;
                                    }
                                }
                                Some(Choice::Download(id, save)) => {
                                    attachments.prompt = None;
                                    home.download(client, vault, id, save).await?;
                                }
                                Some(Choice::Cancel) => attachments.prompt = None,
                                None => {}
                            }
                        }
                        Key::Esc if selected.is_some()=>{attachments.selected=None;skip=0;}
                        Key::Esc=>break,
                        Key::F(6) if peer > 0 && key.kind==KeyEventKind::Press=>{
                            feedback.stop(client, vault, peer).await?;
                            attachments.selected=home.direct.rows.iter().rev().find(|r|r.file.is_some()).map(|r|r.id);
                            if attachments.selected.is_none(){home.notice="当前已加载的消息中没有附件，可向上滚动加载更早消息".into();}
                        }
                        Key::Char('o') if peer > 0 && key.modifiers.contains(Mods::CONTROL) && key.kind==KeyEventKind::Press=>{
                            feedback.stop(client, vault, peer).await?;
                            home.save_draft(client, vault, peer).await?;
                            #[cfg(target_os = "linux")]
                            {
                                attachments.prompt = Some(Prompt::Upload(Editor::from("")));
                            }
                            #[cfg(windows)]
                            if let Some(path)=client.dialog(crate::viewer::pick).await? {
                                home.attach(client,vault,&path).await?;
                                attachments.selected=None;
                                skip=0;
                            }
                        }
                        Key::Up|Key::Down if selected.is_some()=>{
                            let id=selected.unwrap_or_default();
                            if key.code==Key::Up {
                                if !home.direct.rows.iter().any(|r|r.id<id&&r.file.is_some()) && !home.direct.cursor.is_empty() {
                                    home.history(client,vault,true).await?;
                                }
                                attachments.selected=home.direct.rows.iter().rev().find(|r|r.id<id&&r.file.is_some()).map(|r|r.id).or(selected);
                            } else {
                                attachments.selected=home.direct.rows.iter().find(|r|r.id>id&&r.file.is_some()).map(|r|r.id).or(selected);
                            }
                        }
                        #[cfg(target_os = "linux")]
                        Key::Char('s' | 'S') if selected.is_some() && key.kind == KeyEventKind::Press
                            && !key.modifiers.intersects(Mods::CONTROL | Mods::ALT) => {
                            if let Some(id) = selected {
                                if let Some(file) = home.attachment(id) {
                                    attachments.prompt = Some(Prompt::Save(id, file.clone(), Editor::from("")));
                                }
                            }
                        }
                        Key::Enter if selected.is_some() && key.kind==KeyEventKind::Press=>{
                            #[cfg(windows)]
                            if let Some(id)=selected {home.download(client,vault,id,None).await?;}
                            #[cfg(target_os = "linux")]
                            if let Some(id) = selected {
                                if let Some(file) = home.attachment(id) {
                                    match crate::viewer::check_preview(&file.mime_type) {
                                        Ok(()) => attachments.prompt = Some(Prompt::Preview(id, file.clone())),
                                        Err(error) => home.notice = error.to_string(),
                                    }
                                }
                            }
                        }
                        _ if selected.is_some()=>{}
                        Key::Enter if key.modifiers.is_empty()=>{
                            if key.kind==KeyEventKind::Press && !editor.text.trim().is_empty() {
                                home.send(client,vault,&editor.text).await?;
                                feedback.stop(client, vault, peer).await?;
                                if home.notice.is_empty() {skip=0;}
                            }
                        }
                        Key::Up|Key::PageUp=>{
                            if top && !home.direct.cursor.is_empty(){home.history(client,vault,true).await?;}
                            skip+=if key.code==Key::Up {1} else {10};
                        }
                        Key::Down|Key::PageDown=>skip=skip.saturating_sub(if key.code==Key::Down {1} else {10}),
                        _=>{
                            editor.key(key);
                            if editor.text != home.drafts.text(peer) {
                                feedback.edit(peer, editor.text.is_empty(), focus);
                            }
                            edited(home, peer, &editor, &mut deadline);
                        }
                    }
                }
                _=>{}
            }
        }
    }
    feedback.stop(client, vault, peer).await?;
    if quit {
        home.flush_drafts(client, vault).await?;
    } else {
        home.save_draft(client, vault, peer).await?;
    }
    home.direct = Default::default();
    Ok(quit)
}
