//! Synthetic scenes exercise the real Direct2D/DirectWrite renderer without an HWND or RPC connection.
use super::*;
use std::path::PathBuf;

fn person(id: i32, name: &str) -> rl::User {
    rl::User {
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

#[test]
fn security_details_require_a_fresh_comparison_before_approval() {
    use center::Control;
    use ripple_client_core::{HistoryTicket, SecurityCenter, SecurityDevice};
    for (width, dark, scale) in [(420., false, 1.), (780., true, 1.5), (1140., false, 2.)] {
        let mut app = scene(dark);
        let (bridge, commands) = Bridge::detached_with_requests();
        app.bridge = bridge;
        app.w = width;
        app.h = 530.;
        app.home.me = Some(person(11000, "测试"));
        app.pane = Pane::Center;
        let mut data = SecurityCenter {
            platform: 3,
            devices: (1..=6)
                .map(|platform| SecurityDevice {
                    platform,
                    id: format!("platform-{platform}"),
                    login_ms: i64::from(platform),
                })
                .collect(),
            tickets: vec![HistoryTicket {
                id: "example".into(),
                code: "0123 4567 89AB".into(),
                state: 1,
                source: 3,
                target: 1,
                ..Default::default()
            }],
        };
        app.security_update(data.clone(), None);
        let draw = |app: &mut App| {
            app.hits.clear();
            render_offscreen(
                (width * scale) as u32,
                (530. * scale) as u32,
                96. * scale,
                app.p.bg,
                |c| app.paint(c),
            )
            .expect("notification center should render");
            assert!(app.hits.iter().all(|(r, _)| r.0 >= 0.
                && r.1 >= 0.
                && r.0 + r.2 <= width + 1.
                && r.1 + r.3 <= app.h + 1.));
        };
        let has = |app: &App, cmd| {
            app.hits
                .iter()
                .any(|(r, a)| r.3 > 0. && *a == Action::Center(cmd))
        };
        draw(&mut app);
        assert!(has(&app, Control::Select(0)));
        app.center_action(Control::Select(0));
        draw(&mut app);
        assert!(has(&app, Control::Match));
        assert!(!has(&app, Control::Review(true)));
        app.center_action(Control::Review(true));
        assert!(commands.try_recv().is_err());
        app.center_action(Control::Match);
        draw(&mut app);
        assert!(has(&app, Control::Review(true)));
        data.tickets[0].code = "AAAA BBBB CCCC".into();
        app.security_update(data.clone(), None);
        app.center_action(Control::Review(true));
        assert!(commands.try_recv().is_err());
        app.center_action(Control::Match);
        app.center_action(Control::Review(true));
        assert!(
            matches!(commands.try_recv(), Ok(UserAction::HistoryReview(ticket,true))
            if ticket.id == "example" && ticket.code == "AAAA BBBB CCCC")
        );
        app.center_action(Control::Review(true));
        assert!(commands.try_recv().is_err());
        app.center.busy = false;
        app.pane = Pane::Devices;
        draw(&mut app);
        // The local device is first, then remote devices from newest to oldest.
        assert!(has(&app, Control::Request(6)));
        assert!(!has(&app, Control::Request(1)));
        assert!(!has(&app, Control::Request(3)));
        app.wheel(width - 12., 300., -10.);
        draw(&mut app);
        assert!(has(&app, Control::Request(1)));
        assert!(!has(&app, Control::Request(6)));
    }
}
fn message(owner: i32, other: i32, n: i64, sender: i32, text: &str) -> rl::ChatMessage {
    rl::ChatMessage {
        key: Some(rl::MessageKey {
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
        body: Some(rl::MessageBody {
            content: Some(rl::message_body::Content::Text(rl::TextContent {
                text: text.into(),
                ..Default::default()
            })),
        }),
        author_summary: (sender == owner).then_some(rl::ReceiptSummary {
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
        app.home.contacts.push(rl::Contact {
            peer: Some(person(r, name)),
            state: 2,
            ..Default::default()
        });
        let last = if i == 0 {
            app.history.last().unwrap().clone()
        } else {
            message(uid, r, 10 - i as i64, r, text)
        };
        app.home.conversations.push(rl::Conversation {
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
        assert_eq!(
            app.input.layout()[CODE].is_some(),
            app.verification.is_some()
        );
        assert_eq!(
            app.input.layout()[CONFIRM].is_some(),
            app.verification == Some(Verification::Reset)
        );
        let has = |action| app.hits.iter().any(|(_, current)| *current == action);
        if app.verification.is_none() {
            assert!(has(Action::Mode(Some(Verification::Register))));
            assert!(has(Action::Mode(Some(Verification::Reset))));
        } else {
            assert!(has(Action::Mode(None)) && has(Action::Code));
        }
        let fields: Vec<_> = app.input.layout()[MAIL..=CODE].iter().flatten().collect();
        assert!(fields.windows(2).all(|p| p[0].1 + p[0].3 < p[1].1));
        assert!(fields.last().is_some_and(|r| r.1 + r.3 < button.1));
        assert!(app.input.layout()[CHAT].is_none())
    }
    if std::env::var_os("RIPPLE_RENDER_QA").is_some() {
        let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.local/qa");
        std::fs::create_dir_all(&out).unwrap();
        png.save(out.join(format!("desktop-{id}.png"))).unwrap()
    }
}
#[test]
fn profile_inputs_and_save_fit_the_smallest_desktop_window() {
    for (dark, width, scale) in [(false, 420., 1.), (true, 420., 1.5), (false, 1100., 2.)] {
        let mut app = scene(dark);
        app.home.me = Some(person(10001, "示例"));
        app.pane = Pane::Profile;
        app.w = width;
        app.h = 530.;
        render_offscreen(
            (app.w * scale) as u32,
            (app.h * scale) as u32,
            scale * 96.,
            app.p.bg,
            |c| app.paint(c),
        )
        .unwrap();
        let mut bottom = 0.;
        for index in [FIRST, SECOND, GENDER] {
            let field = app.input.layout()[index].unwrap();
            assert!(field.1 > bottom && field.0 >= 0. && field.0 + field.2 <= width);
            bottom = field.1 + field.3;
        }
        let save = app
            .hits
            .iter()
            .find(|(_, action)| *action == Action::Nickname)
            .unwrap()
            .0;
        assert!(save.1 > bottom && save.1 + save.3 <= app.h);
    }
}

#[test]
fn inline_media_keeps_layout_and_hit_testing_stable() {
    use rl::message_body::Content;
    for (dark, width, scale) in [(false, 1140., 1.), (true, 420., 1.5)] {
        let mut app = scene(dark);
        with_messages(&mut app);
        app.w = width;
        app.h = 864.;
        app.history.truncate(3);
        let file = |mime: &str| rl::FileInfo {
            mime_type: mime.into(),
            ..Default::default()
        };
        app.history[0].body.as_mut().unwrap().content = Some(Content::Image(rl::ImageContent {
            width: 240,
            height: 140,
            image: Some(file("image/jpeg")),
            thumbnail: None,
        }));
        app.history[1].body.as_mut().unwrap().content = Some(Content::File(file("video/mp4")));
        app.history[2].body.as_mut().unwrap().content = Some(Content::Audio(rl::AudioContent {
            file: Some(file("audio/mp4")),
            duration_ms: 5900,
        }));
        let render = |app: &mut App| {
            app.hits.clear();
            render_offscreen(
                (app.w * scale) as u32,
                (app.h * scale) as u32,
                scale * 96.,
                app.p.bg,
                |c| {
                    app.bubbles.restore(c);
                    app.paint(c);
                },
            )
            .unwrap()
        };
        let rows = |app: &App| {
            app.hits
                .iter()
                .filter_map(|(rect, a)| matches!(a, Action::Message(_)).then_some(*rect))
                .collect::<Vec<_>>()
        };
        let placeholder = render(&mut app);
        let bounds = rows(&app);
        assert_eq!(bounds.len(), 3);
        for (token, id) in [(1, 11), (2, 10)] {
            app.thumbnails(&[11, 10]);
            assert!(app.bubbles.pending(token));
            app.bubbles.finish(token + 1, None, None);
            assert!(app.bubbles.pending(token));
            let edge = if id == 11 { 140 } else { 240 };
            let pixels = [40, 120, 230, 255].repeat(edge * 140);
            app.bubbles.finish(
                token,
                Some(Photo {
                    width: edge as u32,
                    height: 140,
                    pixels,
                }),
                None,
            );
        }
        app.message(12, false);
        assert!(app.player.is_none() && app.bubbles.voice.is_some());
        app.playback(Playback::Position {
            fraction: 0.35,
            paused: false,
        });
        let ready = render(&mut app);
        if std::env::var_os("RIPPLE_RENDER_QA").is_some() {
            let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.local/qa");
            std::fs::create_dir_all(&out).unwrap();
            ready
                .save(out.join(format!("desktop-inline-{dark}.png")))
                .unwrap();
        }
        assert!(bounds == rows(&app));
        for r in &bounds[1..] {
            let (x, y) = (((r.0 + 25.) * scale) as u32, ((r.1 + 25.) * scale) as u32);
            assert_ne!(placeholder.get_pixel(x, y), ready.get_pixel(x, y));
            assert_eq!(ready.get_pixel(x, y).0, [230, 120, 40, 255]);
        }
        let track = app
            .hits
            .iter()
            .find(|(_, a)| *a == Action::Seek(12))
            .unwrap()
            .0;
        assert!(app.hit(track.0 + 1., track.1 + 1.) == Some(Action::Seek(12)));
        app.begin_seek(12, track.0);
        assert!(app.drag_voice(track.0 + track.2 * 1.5, WM_MOUSEMOVE));
        assert!(app.end_seek(None));
        app.begin_seek(12, track.0);
        assert!(app.end_seek(Some(track.0 + track.2 * 0.73)));
        app.playback(Playback::Ended);
        render(&mut app);
        assert!(app.bubbles.voice.is_none() && app.player.is_none());
        assert!(app.hit(track.0 + 1., track.1 + 1.) == Some(Action::Message(12)));
        assert!(bounds == rows(&app));
    }
}

#[test]
fn android_emoji_picker_and_variants_stay_above_native_input() {
    for (width, scale) in [(442., 1.), (780., 1.5), (1140., 1.)] {
        let mut app = scene(width == 780.);
        with_messages(&mut app);
        app.w = width;
        app.h = if width == 442. { 540. } else { 740. };
        app.emoji = true;
        let (w, h) = ((app.w * scale) as u32, (app.h * scale) as u32);
        let image = render_offscreen(w, h, scale * 96., app.p.bg, |c| app.paint(c)).unwrap();
        let bounds = app.picker.bounds;
        assert!(bounds.0 >= 0. && bounds.1 >= 75. && bounds.0 + bounds.2 <= app.w);
        assert!(bounds.1 + bounds.3 < app.input.layout()[CHAT].unwrap().1);
        assert_eq!(
            app.hits
                .iter()
                .filter(|(_, a)| matches!(a, Action::Category(_)))
                .count(),
            8
        );
        assert_eq!(
            app.hits
                .iter()
                .filter(|(_, a)| matches!(a, Action::Emote(_, 0)))
                .count(),
            40
        );
        assert!(matches!(
            app.hit(bounds.0 + 27., bounds.1 + 70.),
            Some(Action::Emote(0, 0))
        ));
        if let Some(folder) = std::env::var_os("RIPPLE_EMOJI_QA") {
            image
                .save(PathBuf::from(folder).join(format!("picker-{width}.png")))
                .unwrap();
        }
        let group = crate::emoji::CATALOG
            .groups
            .iter()
            .position(|g| g.choices.len() == 26)
            .unwrap();
        app.picker.expand(group);
        app.hits.clear();
        render_offscreen(w, h, scale * 96., app.p.bg, |c| app.paint(c)).unwrap();
        assert!(app.hits.iter().any(|(_, a)| *a == Action::Emote(group, 25)));
        app.picker.jump(7);
        app.picker.scroll(999);
        app.hits.clear();
        render_offscreen(w, h, scale * 96., app.p.bg, |c| app.paint(c)).unwrap();
        assert!(app
            .hits
            .iter()
            .any(|(_, a)| *a == Action::Emote(crate::emoji::CATALOG.groups.len() - 1, 0)));
    }
}

#[test]
fn login_and_conversations() {
    render(scene(false), "login", 1., Action::Login);
    let mut register = scene(true);
    register.verification = Some(Verification::Register);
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

fn hidden_input_parent() -> HWND {
    use std::ptr;
    use windows_sys::{w, Win32::System::LibraryLoader::GetModuleHandleW};
    // Exercise native edit controls without a visible window, network or saved accounts.
    let parent = unsafe {
        CreateWindowExW(
            0,
            w!("STATIC"),
            ptr::null(),
            WS_POPUP,
            0,
            0,
            420,
            530,
            ptr::null_mut(),
            ptr::null_mut(),
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        )
    };
    assert!(!parent.is_null());
    parent
}

#[test]
fn chat_action_changes_only_the_header_and_restores_the_conversation() {
    let mut app = scene(false);
    with_messages(&mut app);
    let frame = |app: &mut App| {
        render_offscreen(app.w as u32, app.h as u32, 96., app.p.bg, |c| app.paint(c)).unwrap()
    };
    let initial = frame(&mut app);
    let until = Instant::now() + Duration::from_secs(6);
    app.feedback
        .receive(app.room, rl::ChatAction::Typing, until);
    let active = frame(&mut app);
    let changed: Vec<_> = initial
        .enumerate_pixels()
        .filter(|(x, y, pixel)| *pixel != active.get_pixel(*x, *y))
        .collect();
    assert!(!changed.is_empty());
    assert!(changed.iter().all(|(_, y, _)| (37..62).contains(y)));
    app.feedback.receive(app.room, rl::ChatAction::Idle, until);
    assert_eq!(frame(&mut app), initial);
}

#[test]
fn avatar_stays_visible_through_activation_and_replaces_only_on_matching_reply() {
    let parent = hidden_input_parent();
    let mut app = scene(false);
    app.hwnd = parent;
    app.input = Inputs::create(parent).unwrap();
    let (bridge, requests) = Bridge::detached_with_requests();
    app.bridge = bridge;
    let mut home = Snapshot::default();
    let id = 10101;
    home.me = Some(person(id, "测试"));
    home.me.as_mut().unwrap().avatar_file_id = vec![1];
    let photo = |v| {
        Event::Avatar(
            id,
            vec![v],
            Photo {
                width: 1,
                height: 1,
                pixels: vec![v, 0, 0, 255],
            },
        )
    };
    let send = |app: &mut App, event| {
        app.bridge.notify.send(event);
        app.events();
    };
    send(&mut app, Event::Home(Box::new(home.clone())));
    send(&mut app, photo(1));
    app.preview = Some((id, 1.));
    app.foreground();
    assert!(matches!(requests.try_recv(), Ok(UserAction::Sync)));
    send(&mut app, Event::Home(Box::new(home.clone())));
    assert_eq!(app.avatars[&id].1.pixels[0], 1);
    home.me.as_mut().unwrap().avatar_file_id = vec![2];
    send(&mut app, Event::Home(Box::new(home.clone())));
    assert_eq!(app.avatars[&id].1.pixels[0], 1);
    send(&mut app, photo(2));
    send(&mut app, photo(1));
    send(&mut app, Event::AvatarUnavailable(id, vec![1]));
    assert_eq!(app.avatars[&id].1.pixels[0], 2);
    assert!(app.preview.is_some());
    send(&mut app, Event::AvatarUnavailable(id, vec![2]));
    assert!(app.avatars.is_empty() && app.preview.is_none());
    send(&mut app, photo(2));
    send(&mut app, Event::ProfilesInvalidated);
    assert!(app.avatars.is_empty());
    home.me.as_mut().unwrap().avatar_file_id.clear();
    send(&mut app, Event::Home(Box::new(home)));
    send(&mut app, photo(2));
    assert!(app.avatars.is_empty());
    unsafe { DestroyWindow(parent) };
}

#[test]
fn blank_click_closes_the_picker_and_variants_without_changing_the_draft() {
    let parent = hidden_input_parent();
    let mut app = scene(false);
    app.hwnd = parent;
    app.input = Inputs::create(parent).unwrap();
    with_messages(&mut app);
    app.input.set(CHAT, "草稿");
    app.action(Action::Emoji);
    render_offscreen(1140, 740, 96., app.p.bg, |canvas| app.paint(canvas)).unwrap();
    let panel = app.picker.bounds;
    app.point(panel.0 + 3., panel.1 + 70., WM_LBUTTONDOWN);
    assert!(app.emoji && app.input.text(CHAT) == "草稿");
    app.point(panel.0 + 27., panel.1 + 70., WM_LBUTTONDOWN);
    let draft = app.input.text(CHAT);
    let groups = &crate::emoji::CATALOG.groups;
    assert_eq!(draft, format!("草稿{}", groups[0].choices[0].0));
    assert!(app.emoji);

    let group = groups.iter().position(|g| g.choices.len() > 1).unwrap();
    app.action(Action::Variants(group));
    app.hits.clear();
    render_offscreen(1140, 740, 96., app.p.bg, |canvas| app.paint(canvas)).unwrap();
    let blank = panel.0 - 9.;
    assert!(app.hit(blank, 100.).is_none());
    app.point(blank, 100., WM_MOUSEMOVE);
    app.point(blank, 100., WM_RBUTTONUP);
    assert!(app.emoji && app.picker.variants.is_some());
    app.point(blank, 100., WM_LBUTTONDOWN);
    assert!(!app.emoji && app.picker.variants.is_none());
    assert!(app.hit(panel.0 + 27., panel.1 + 70.).is_none());
    assert_eq!(app.input.text(CHAT), draft);
    unsafe { DestroyWindow(parent) };
}

#[test]
fn reset_validates_both_passwords_and_returns_to_sign_in_without_secrets() {
    let parent = hidden_input_parent();
    let (bridge, requests) = Bridge::detached_with_requests();
    let mut app = App::state(
        parent,
        1.,
        Palette::from_dark(false),
        Inputs::create(parent).unwrap(),
        bridge,
    );
    app.loading = false;
    let email = "user@example.test";
    let pass = "🌊".repeat(20);
    app.input.set(MAIL, email);
    app.input.set(PASS, "previous");
    app.action(Action::Mode(Some(Verification::Reset)));
    assert!(app.input.text(PASS).is_empty());
    app.action(Action::Code);
    assert!(matches!(
        requests.try_recv(),
        Ok(UserAction::Code(Verification::Reset, who)) if who == email
    ));
    let challenge = EmailChallenge {
        purpose: Verification::Reset,
        email: email.to_owned(),
        id: operation(),
        operation: operation(),
        resend_at: Instant::now() + Duration::from_secs(60),
    };
    app.bridge.notify.send(Event::Code(challenge.clone()));
    app.bridge.notify.send(Event::Ready);
    app.events();
    app.input.set(MAIL, "other@example.test");
    assert!(app.challenge().is_none() && app.code_delay().is_zero());
    app.input.set(MAIL, email);
    app.action(Action::Mode(None));
    app.action(Action::Mode(Some(Verification::Register)));
    assert!(app.challenge().is_none() && app.code_delay().is_zero());
    app.bridge.notify.send(Event::Code(EmailChallenge {
        purpose: Verification::Register,
        id: operation(),
        operation: operation(),
        ..challenge.clone()
    }));
    app.events();
    app.action(Action::Mode(None));
    app.action(Action::Mode(Some(Verification::Reset)));
    assert!(app.challenge().is_some_and(|c| c.id == challenge.id));
    app.action(Action::Code);
    assert!(requests.try_recv().is_err());
    app.input.set(CODE, "012345");
    app.input.set(PASS, &pass);
    app.input.set(CONFIRM, "mismatch");
    app.action(Action::Login);
    assert!(!app.busy && requests.try_recv().is_err());
    app.input.set(CONFIRM, &pass);
    app.action(Action::Login);
    assert!(matches!(
        requests.try_recv(),
        Ok(UserAction::Auth(who, value, Some((sent, code))))
            if who == email && *value == pass && *code == "012345"
                && sent.purpose == Verification::Reset && sent.id == challenge.id
    ));
    app.bridge
        .notify
        .send(Event::PasswordReset(email.to_owned()));
    app.bridge.notify.send(Event::Ready);
    app.events();
    assert!(app.verification.is_none() && app.challenges.is_empty() && !app.busy);
    assert_eq!(app.input.text(MAIL), email);
    for field in [PASS, CONFIRM, CODE] {
        assert!(app.input.text(field).is_empty());
    }
    assert!(requests.try_recv().is_err());
    unsafe { DestroyWindow(parent) };
}

#[test]
fn password_reset_fits_the_minimum_window_at_each_scale() {
    for scale in [1., 1.5, 2.] {
        let mut app = scene(scale == 1.5);
        app.w = 420.;
        app.h = 530.;
        app.verification = Some(Verification::Reset);
        app.info = Some(("如果该邮箱已注册，请查收重设验证码。", Instant::now()));
        render(
            app,
            &format!("password-reset-{scale}"),
            scale,
            Action::Login,
        );
    }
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
