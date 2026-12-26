//! The selected room is fixed while editing, even when incoming events reorder the lists.
use super::*;
use crate::console::{clock, wrap};
use time::UtcOffset;
use tokio::time::sleep_until;

const IDLE: Duration = Duration::from_millis(1100);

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
    selected: Option<i64>,
) -> io::Result<(Vec<i64>, bool)> {
    let (w, h) = terminal::size()?;
    let mut p = Canvas::new(w, h);
    let mut ids = vec![];
    let mut top = false;
    if p.begin()? {
        let peer = home.direct.peer;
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
            &format!("Ripple   /   {name}     #{}", peer.abs()),
        )?;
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
            let tick = match (own, peer > 0 && row.read) {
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
            let mark = (peer > 0 && !own && !row.read).then_some(row.id);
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
        for (i, (id, color, line)) in lines[start..end].iter().enumerate() {
            if let Some(id) = *id {
                if ids.last() != Some(&id) && ids.len() < 256 {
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
            if selected.is_some() {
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
    let mut selected = None;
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
        if selected.is_some_and(|id| {
            !home
                .direct
                .rows
                .iter()
                .any(|row| row.id == id && row.file.is_some())
        }) {
            selected = None;
        }
        let (visible, top) = draw(home, &editor, &mut skip, selected)?;
        if focus && !visible.is_empty() {
            home.read_visible(client, vault, visible).await?;
        }
        tokio::select! {
            _ = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                home.save_draft(client, vault, peer).await?;
                deadline = home.drafts.dirty(peer).then(|| Instant::now() + Duration::from_secs(30));
            }
            ready = client.stream.fill_buf() => {
                ready?;
                if timeout(RPC_TIMEOUT,client.receive()).await??.is_some() {return Err(unexpected());}
            }
            _=timer.tick()=>{client.ping().await?;client.inbox_dirty=true;}
            event=input.recv()=> match event.ok_or(io::ErrorKind::UnexpectedEof)?? {
                Event::FocusLost=>{
                    focus=false;
                    home.save_draft(client, vault, peer).await?;
                    deadline = home.drafts.dirty(peer).then(|| Instant::now() + Duration::from_secs(30));
                }
                Event::FocusGained=>{
                    focus=true;
                    client.inbox_dirty=true;
                }
                Event::Paste(text) if selected.is_none()=>{
                    editor.insert(&text.replace("\r\n","\n"));
                    edited(home, peer, &editor, &mut deadline);
                }
                Event::Key(key) if key.kind!=KeyEventKind::Release=>{
                    home.notice.clear();
                    match key.code {
                        Key::Esc if selected.is_some()=>{selected=None;skip=0;}
                        Key::Esc=>break,
                        Key::F(6) if peer > 0 && key.kind==KeyEventKind::Press=>{
                            selected=home.direct.rows.iter().rev().find(|r|r.file.is_some()).map(|r|r.id);
                            if selected.is_none(){home.notice="当前已加载的消息中没有附件，可向上滚动加载更早消息".into();}
                        }
                        Key::Char('o') if peer > 0 && key.modifiers.contains(Mods::CONTROL) && key.kind==KeyEventKind::Press=>{
                            home.save_draft(client, vault, peer).await?;
                            if let Some(path)=client.dialog(crate::viewer::pick).await? {
                                home.attach(client,vault,&path).await?;
                                selected=None;
                                skip=0;
                            }
                        }
                        Key::Up|Key::Down if selected.is_some()=>{
                            let id=selected.unwrap_or_default();
                            if key.code==Key::Up {
                                if !home.direct.rows.iter().any(|r|r.id<id&&r.file.is_some()) && !home.direct.cursor.is_empty() {
                                    home.history(client,vault,true).await?;
                                }
                                selected=home.direct.rows.iter().rev().find(|r|r.id<id&&r.file.is_some()).map(|r|r.id).or(selected);
                            } else {
                                selected=home.direct.rows.iter().find(|r|r.id>id&&r.file.is_some()).map(|r|r.id).or(selected);
                            }
                        }
                        Key::Enter if selected.is_some() && key.kind==KeyEventKind::Press=>{
                            if let Some(id)=selected {home.download(client,vault,id,None).await?;}
                        }
                        Key::F(10)=>{quit=true;break;},
                        Key::Char('c') if key.modifiers.contains(Mods::CONTROL)=>{quit=true;break;},
                        _ if selected.is_some()=>{}
                        Key::Enter if key.modifiers.is_empty()=>{
                            if key.kind==KeyEventKind::Press && !editor.text.trim().is_empty() {
                                home.send(client,vault,&editor.text).await?;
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
                            edited(home, peer, &editor, &mut deadline);
                        }
                    }
                }
                _=>{}
            }
        }
    }
    if quit {
        home.flush_drafts(client, vault).await?;
    } else {
        home.save_draft(client, vault, peer).await?;
    }
    home.direct = Default::default();
    Ok(quit)
}
