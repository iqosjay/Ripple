//! The selected peer is fixed while editing, even when a new request reorders contacts.
use super::*;
use crate::console::{clock, wrap};
use time::UtcOffset;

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
        let name = &home
            .contacts
            .iter()
            .find(|c| c.id == peer)
            .ok_or_else(unexpected)?
            .nickname;
        p.line(0, MINT, PANEL, &format!("Ripple   /   {name}     #{peer}"))?;
        let zone = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
        let mut lines = vec![];
        let mut target = None;
        for row in &home.direct.rows {
            let active = selected == Some(row.id);
            if active {
                target = Some(lines.len());
            }
            let own = row.sender == home.uid;
            let by = if own { "我" } else { name.as_str() };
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
        }
        p.line(
            h - 1,
            MUTED,
            PANEL,
            if selected.is_some() {
                "↑↓ 选择附件   Enter 打开   Esc 返回输入"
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
    editor: &mut Editor,
    input: &mut tokio::sync::mpsc::Receiver<io::Result<Event>>,
) -> io::Result<bool> {
    home.notice.clear();
    home.open(client, vault, peer).await?;
    let mut focus = true;
    let mut skip = 0usize;
    let mut selected = None;
    let mut timer = interval_at(Instant::now() + client.heartbeat, client.heartbeat);
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    while home.direct.peer == peer {
        if client.inbox_dirty {
            client.inbox_dirty = false;
            home.history(client, vault, false).await?;
            if home.direct.peer != peer {
                break;
            }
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
        let (visible, top) = draw(home, editor, &mut skip, selected)?;
        if focus && !visible.is_empty() {
            home.read_visible(client, vault, visible).await?;
        }
        tokio::select! {
            ready = client.stream.fill_buf() => {
                ready?;
                if timeout(RPC_TIMEOUT,client.receive()).await??.is_some() {return Err(unexpected());}
            }
            _=timer.tick()=>{client.ping().await?;client.inbox_dirty=true;}
            event=input.recv()=> match event.ok_or(io::ErrorKind::UnexpectedEof)?? {
                Event::FocusLost=>focus=false,
                Event::FocusGained=>focus=true,
                Event::Paste(text) if selected.is_none()=>editor.insert(&text.replace("\r\n","\n")),
                Event::Key(key) if key.kind!=KeyEventKind::Release=>{
                    home.notice.clear();
                    match key.code {
                        Key::Esc if selected.is_some()=>{selected=None;skip=0;}
                        Key::Esc=>break,
                        Key::F(6) if key.kind==KeyEventKind::Press=>{
                            selected=home.direct.rows.iter().rev().find(|r|r.file.is_some()).map(|r|r.id);
                            if selected.is_none(){home.notice="当前已加载的消息中没有附件，可向上滚动加载更早消息".into();}
                        }
                        Key::Char('o') if key.modifiers.contains(Mods::CONTROL) && key.kind==KeyEventKind::Press=>{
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
                        Key::F(10)=>return Ok(true),
                        Key::Char('c') if key.modifiers.contains(Mods::CONTROL)=>return Ok(true),
                        _ if selected.is_some()=>{}
                        Key::Enter if key.modifiers.is_empty()=>{
                            if key.kind==KeyEventKind::Press && !editor.text.trim().is_empty() {
                                home.send(client,vault,&editor.text).await?;
                                if home.notice.is_empty() {*editor=Editor::default();skip=0;}
                            }
                        }
                        Key::Up|Key::PageUp=>{
                            if top && !home.direct.cursor.is_empty(){home.history(client,vault,true).await?;}
                            skip+=if key.code==Key::Up {1} else {10};
                        }
                        Key::Down|Key::PageDown=>skip=skip.saturating_sub(if key.code==Key::Down {1} else {10}),
                        _=>editor.key(key),
                    }
                }
                _=>{}
            }
        }
    }
    home.direct = Default::default();
    Ok(false)
}
