//! Synthetic scenes exercise the real Direct2D/DirectWrite renderer without an HWND or RPC connection.
use super::*;
use std::path::PathBuf;

fn person(id: i32, name: &str) -> pb::User {
    pb::User {
        user_id: id,
        nickname: name.into(),
        ..Default::default()
    }
}
fn scene(dark: bool) -> App {
    let mut app = App::state(
        std::ptr::null_mut(),
        1.,
        Palette::from_dark(dark),
        Inputs::detached(),
        Bridge::detached(),
    );
    app.loading = false;
    app.online = true;
    app.w = 1140.;
    app.h = 740.;
    app
}
fn message(owner: i32, other: i32, n: i64, sender: i32, text: &str) -> pb::ChatMessage {
    pb::ChatMessage {
        key: Some(pb::MessageKey {
            conversation_id: ripple_client_core::conversation(owner, other),
            message_id: n,
        }),
        sender_id: sender,
        created_at: time::OffsetDateTime::now_utc()
            .to_offset(time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC))
            .replace_time(time::Time::from_hms(9, 15, 0).unwrap())
            .unix_timestamp()
            * 1000
            + n * 120000,
        body: Some(pb::MessageBody {
            content: Some(pb::message_body::Content::Text(pb::TextContent {
                text: text.into(),
                ..Default::default()
            })),
        }),
        author_summary: (sender == owner).then_some(pb::ReceiptSummary {
            recipients: 1,
            delivered: 1,
            read: 1,
        }),
        ..Default::default()
    }
}
fn with_messages(app: &mut App) {
    let uid = 10100;
    app.home.me = Some(person(uid, "闻溪"));
    app.room = 10101;
    app.history = [
        (app.room, "明天去看海吗？"),
        (uid, "好呀！几点出发？"),
        (
            app.room,
            "早上八点在车站见，搭第一班直达海边的车。车程大概一小时。",
        ),
        (
            uid,
            "好，我会带上相机和三脚架。
记得带一件外套，海边风大。",
        ),
        (app.room, "没问题，明天见！☀️"),
    ]
    .iter()
    .enumerate()
    .map(|(n, &(from, text))| message(uid, app.room, 10 + n as i64, from, text))
    .collect();
    for (i, (r, name, text)) in [
        (10101, "林夏", "明天见！"),
        (BOT, "Ripple Bot", "Hello, Ripple!"),
        (10102, "陈星", "是的，已经收到。"),
        (10103, "小杨", "周日见"),
        (10104, "李明", "新图发给你了"),
        (10105, "于青青", "好的"),
    ]
    .into_iter()
    .enumerate()
    {
        app.home.contacts.push(pb::Contact {
            peer: Some(person(r, name)),
            state: 2,
            ..Default::default()
        });
        let last = if i == 0 {
            app.history.last().unwrap().clone()
        } else {
            message(uid, r, 10 - i as i64, r, text)
        };
        app.home.conversations.push(pb::Conversation {
            conversation_id: app.home.id(r),
            unread_count: if i == 2 { 3 } else { 0 },
            last_message: Some(last),
            ..Default::default()
        });
    }
    app.home.unsynced.insert(10103, "周日几点？".into());
    let mut d = app.home.dialog(10101);
    d.pinned = true;
    app.home.dialogs.push(d);
}
fn render(mut app: App, id: &str, scale: f32, expected: Action) {
    let width = (app.w * scale) as u32;
    let height = (app.h * scale) as u32;
    let png = render_offscreen(width, height, scale * 96., app.p.bg, |c| {
        app.paint(c);
        for rect in app.input.layout().iter().flatten() {
            assert!(
                rect.0 >= 0.
                    && rect.1 >= 0.
                    && rect.0 + rect.2 <= app.w
                    && rect.1 + rect.3 <= app.h
            );
        }
    })
    .expect("Direct2D to WIC");
    let button = app
        .hits
        .iter()
        .find(|(_, a)| *a == expected)
        .expect("Missing primary action")
        .0;
    let sample = png
        .get_pixel(
            ((button.0 + 5.) * scale) as _,
            ((button.1 + button.3 / 2.) * scale) as _,
        )
        .0;
    assert_eq!(
        u32::from_be_bytes([0, sample[0], sample[1], sample[2]]),
        app.p.primary
    );
    assert!(app.hits.iter().all(|(r, _)| r.0 >= 0.
        && r.1 >= 0.
        && r.0 + r.2 <= app.w + 1.
        && r.1 + r.3 <= app.h + 1.));
    if app.room != 0 {
        assert_eq!(
            app.hits
                .iter()
                .filter(|(_, a)| matches!(a, Action::Message(_)))
                .count(),
            5
        );
        assert!(app.input.layout()[CHAT].is_some());
        let has_sidebar = app.split() > 0.;
        assert_eq!(app.input.layout()[SEARCH].is_some(), has_sidebar);
        if has_sidebar {
            let row = app
                .hits
                .iter()
                .find(|(_, a)| *a == Action::Open(app.room))
                .expect("Selected chat is in the sidebar")
                .0;
            let pixel = |x: f32, y: f32| png.get_pixel((x * scale) as _, (y * scale) as _).0;
            // Sample the interior near the avatar edge, away from the glyph.
            let cy = row.1 + 34.;
            assert_ne!(pixel(row.0 + 16., cy), pixel(row.0 + 5., cy));
        }
        let mut bubbles = app
            .hits
            .iter()
            .filter_map(|(rect, action)| matches!(action, Action::Message(_)).then_some(*rect))
            .collect::<Vec<_>>();
        bubbles.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert!(bubbles
            .windows(2)
            .all(|pair| pair[0].1 + pair[0].3 < pair[1].1));
        let message_input = app.input.layout()[CHAT].unwrap();
        assert!(bubbles
            .last()
            .is_some_and(|last| last.1 + last.3 < message_input.1));
    } else {
        assert!(app.input.layout()[MAIL].is_some() && app.input.layout()[PASS].is_some());
        assert_eq!(app.input.layout()[CODE].is_some(), app.register);
        assert!(app.input.layout()[CHAT].is_none())
    }
    if std::env::var_os("RIPPLE_RENDER_QA").is_some() {
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.local/qa");
        std::fs::create_dir_all(&out).unwrap();
        png.save(out.join(format!("desktop-{id}.png"))).unwrap()
    }
}
#[test]
fn login_and_conversations() {
    render(scene(false), "login", 1., Action::Login);
    let mut register = scene(true);
    register.register = true;
    render(register, "registration-dark", 1., Action::Login);
    for (dark, scale) in [(false, 1.), (true, 1.5)] {
        let mut app = scene(dark);
        with_messages(&mut app);
        render(
            app,
            if dark { "chat-dark" } else { "chat" },
            scale,
            Action::Send,
        )
    }
    let mut narrow = scene(false);
    with_messages(&mut narrow);
    narrow.w = 442.;
    narrow.h = 720.;
    render(narrow, "narrow", 2., Action::Send)
}

#[test]
fn private_call_buttons_and_incoming_controls_do_not_overlap() {
    for width in [442., 780., 1140.] {
        let mut app = scene(width == 780.);
        with_messages(&mut app);
        app.w = width;
        let room = app.room;
        let draw = |app: &mut App| {
            app.hits.clear();
            render_offscreen(width as u32, 740, 96., app.p.bg, |canvas| app.paint(canvas))
                .expect("Call controls must render");
        };
        let target = |app: &App, a: Action| {
            let rect = app.hits.iter().find(|(_, action)| *action == a).unwrap().0;
            assert!(app.hit(rect.0 + rect.2 / 2., rect.1 + rect.3 / 2.) == Some(a));
            assert!(rect.0 >= 0. && rect.0 + rect.2 <= app.w);
            rect
        };
        draw(&mut app);
        let voice = target(&app, Action::Dial(room, false));
        let video = target(&app, Action::Dial(room, true));
        assert!(voice.0 + voice.2 <= video.0);
        assert!(video.0 + video.2 <= target(&app, Action::More).0);
        let id = [42; 16];
        let ring = CallInfo {
            id,
            peer: room,
            video: true,
            outgoing: false,
            accepted: false,
        };
        app.call = Some(ring);
        draw(&mut app);
        assert_eq!(app.hits.len(), 2);
        let reject = target(&app, Action::HangUp(id));
        assert!(reject.0 + reject.2 <= target(&app, Action::Answer(id)).0);
        app.call = Some(CallInfo {
            outgoing: true,
            ..ring
        });
        draw(&mut app);
        assert_eq!(app.hits.len(), 1);
        target(&app, Action::HangUp(id));
        app.call = Some(CallInfo {
            accepted: true,
            ..ring
        });
        draw(&mut app);
        target(&app, Action::HangUp(id));
        assert!(!app
            .hits
            .iter()
            .any(|(_, action)| matches!(action, Action::Dial(..))));
        app.call = None;
        app.pane = Pane::Detail;
        draw(&mut app);
        target(&app, Action::Panel(Pane::Remark));
        app.pane = Pane::Remark;
        draw(&mut app);
        target(&app, Action::SaveRemark);
        assert!(app.input.layout()[FIRST].is_some());
        app.pane = Pane::None;
        app.room = BOT;
        draw(&mut app);
        assert!(!app
            .hits
            .iter()
            .any(|(_, action)| matches!(action, Action::Dial(..))));
    }
}
