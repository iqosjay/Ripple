use super::*;
use Action::*;

fn display_bio(user: &rl::User) -> &str {
    if user.bio.is_empty() {
        "这家伙很懒，什么东西都没有留下~"
    } else {
        &user.bio
    }
}

fn public_profile(user: &rl::User) -> String {
    if user.gender.is_empty() {
        display_bio(user).to_owned()
    } else {
        format!("性别  ·  {}\n{}", user.gender, display_bio(user))
    }
}

impl App {
    pub(super) fn split(&self) -> f32 {
        if self.w < 780. {
            0.
        } else {
            (68. + self.column).min(self.w - 394.)
        }
    }
    pub(super) fn hitbox(&mut self, r: Rect, a: Action) -> bool {
        self.hits.push((r, a));
        self.hover == Some(a)
    }
    pub(super) fn button(&mut self, c: &Canvas, r: Rect, label: &str, a: Action, primary: bool) {
        let p = self.p;
        let hover = self.hitbox(r, a);
        let color = if primary {
            if hover {
                0x633bd0
            } else {
                p.primary
            }
        } else if hover {
            p.selected
        } else {
            p.hot
        };
        c.fill(r, 8., color);
        c.center(r, label, 14, if primary { 0xffffff } else { p.accent })
    }
    pub(super) fn tool(&mut self, c: &Canvas, r: Rect, icon: &str, a: Action) {
        if self.hitbox(r, a) {
            c.fill(r, 8., self.p.selected)
        }
        c.icon(
            r,
            icon,
            18,
            if self.hover == Some(a) {
                self.p.accent
            } else {
                self.p.dim
            },
        )
    }
    fn field(&mut self, c: &Canvas, r: Rect, id: usize, label: &str) {
        let p = self.p;
        let focus = self.input.focused() == Some(id);
        if !label.is_empty() {
            c.text(r.shift(1., -36.), label, 13, p.dim)
        }
        c.fill(r, 8., if focus { p.accent } else { p.line });
        c.fill(r.inset(if focus { 1.7 } else { 1. }), 7., p.pane);
        self.input
            .show(id, Rect(r.0 + 13., r.1 + (r.3 - 21.) / 2., r.2 - 26., 21.))
    }
    pub(super) fn avatar(&self, c: &Canvas, id: i32, r: Rect) {
        if id == BOT {
            c.icon_mark(r);
            return;
        }
        if self.avatars.contains_key(&id) && c.image(id, r) {
            return;
        }
        let p = self.p;
        // Keep initials consistent across the list, header and incoming bubbles.
        let (surface, ink) = p.avatar(id);
        c.fill(r, r.2 / 2., surface);
        if id < 0 {
            c.icon(r, "\u{E716}", (r.2 * 0.47) as _, ink)
        } else {
            let initial = self
                .home
                .name(id)
                .chars()
                .take(1)
                .collect::<String>()
                .to_uppercase();
            c.center(r, &initial, (r.2 * 0.41) as _, ink)
        }
    }
    pub(super) fn paint(&mut self, c: &Canvas) {
        let p = self.p;
        let (w, h) = (self.w, self.h);
        if let Some(call) = self.ringing() {
            self.call_prompt(c, call);
            return;
        }
        if let Some((id, ratio)) = self.preview {
            c.fill(Rect(0., 0., w, h), 0., 0x15141d);
            let width =
                (w - 60.)
                    .min((h - 100.) * ratio)
                    .min(if id == PREVIEW { 2048. } else { 300. });
            c.image(
                id,
                Rect(
                    (w - width) / 2.,
                    (h - width / ratio) / 2.,
                    width,
                    width / ratio,
                ),
            );
            self.hitbox(Rect(0., 0., w, h), Back);
            c.icon(Rect(w - 54., 10., 44., 44.), "\u{E711}", 20, 0xffffff);
        } else if self.loading {
            c.icon_mark(Rect(w / 2. - 28., h / 2. - 28., 56., 56.))
        } else if self.home.uid() == 0 {
            self.auth(c)
        } else {
            let x = self.split();
            if x > 0. || self.room == 0 && self.pane == Pane::None {
                self.list(c, if x > 0. { x } else { w });
            }
            if self.pane != Pane::None {
                self.panel_view(c, x, w - x)
            } else if self.room != 0 {
                self.chat(c, x, w - x)
            } else if x > 0. {
                let mid = (w + x) / 2.;
                c.icon_mark(Rect(mid - 33., h / 2. - 108., 66., 66.));
                c.center(Rect(x, h / 2. - 25., w - x, 36.), "涟音 Ripple", 24, p.text);
                c.center(
                    Rect(x, h / 2. + 15., w - x, 32.),
                    "选择一个会话开始聊天",
                    14,
                    p.dim,
                );
                if self.home.contact(BOT).is_some() {
                    self.button(
                        c,
                        Rect(mid - 92., h / 2. + 68., 184., 40.),
                        "与 Ripple Bot 聊天",
                        Open(BOT),
                        true,
                    )
                }
            }
        }
        if let Some((s, _)) = self
            .info
            .filter(|_| self.verification != Some(Verification::Reset))
        {
            let bw = (w - 28.).min((s.chars().count() * 15 + 44) as f32);
            let y = if self.home.uid() != 0 && self.room != 0 {
                self.h - 177.
            } else {
                self.h - 51.
            };
            let r = Rect((w - bw) / 2., y, bw, 38.);
            c.fill(r, 10., p.text);
            c.center(r, s, 13, p.pane)
        }
    }
    fn call_prompt(&mut self, c: &Canvas, call: CallInfo) {
        let p = self.p;
        let mid = self.w / 2.;
        let top = (self.h - 344.) / 2.;
        let card = Rect(mid - 184., top, 368., 344.);
        c.fill(card.shift(0., 5.), 22., p.shadow);
        c.fill(card, 22., p.pane);
        let icon = if call.video { "\u{E714}" } else { "\u{E717}" };
        let kind = if call.video {
            "视频通话"
        } else {
            "语音通话"
        };
        c.icon(Rect(mid - 47., top + 21., 26., 26.), icon, 16, p.accent);
        c.bold(Rect(mid - 14., top + 21., 80., 26.), kind, 14, p.accent);
        c.fill(Rect(mid - 55., top + 63., 110., 110.), 55., p.selected);
        self.avatar(c, call.peer, Rect(mid - 48., top + 70., 96., 96.));
        c.center(
            Rect(card.0 + 22., top + 190., 324., 32.),
            &self.home.name(call.peer),
            22,
            p.text,
        );
        let state = if call.outgoing {
            "正在等待对方接听…"
        } else {
            "邀请你加入通话"
        };
        c.center(Rect(card.0 + 22., top + 225., 324., 24.), state, 14, p.dim);
        let end = if call.outgoing {
            Rect(mid - 85., top + 270., 170., 46.)
        } else {
            Rect(mid - 150., top + 270., 143., 46.)
        };
        let label = if call.outgoing {
            "取消呼叫   Esc"
        } else {
            "拒绝   Esc"
        };
        let hover = self.hitbox(end, HangUp(call.id));
        c.fill(end, 10., if hover { p.selected } else { p.hot });
        c.center(end, label, 14, p.danger);
        if !call.outgoing {
            self.button(
                c,
                Rect(mid + 7., top + 270., 143., 46.),
                "接听   F6",
                Answer(call.id),
                true,
            );
        }
    }

    fn auth(&mut self, c: &Canvas) {
        let p = self.p;
        let (w, h) = (self.w, self.h);
        let reset = self.verification == Some(Verification::Reset);
        let height = if self.verification.is_some() {
            512.
        } else {
            442.
        };
        let width = 412f32.min(w - 32.);
        let (x, y) = ((w - width) / 2., (h - height) / 2.);
        for i in 0..5 {
            let radius = 94. + i as f32 * 51.;
            c.ring(w * 0.10, h * 0.12, radius, p.line);
            c.ring(w * 0.93, h * 0.89, radius, p.line)
        }
        let card = Rect(x, y, width, height);
        c.fill(card.shift(0., 6.), 22., p.shadow);
        c.fill(card, 22., p.line);
        c.fill(card.inset(1.), 21., p.pane);
        if reset {
            // Keep the fourth field and the navigation link visible at the minimum window size.
            c.icon_mark(Rect(w / 2. - 73., y + 17., 36., 36.));
            c.center(
                Rect(w / 2. - 27., y + 16., 104., 38.),
                "重设密码",
                24,
                p.text,
            );
            c.center(
                Rect(x + 10., y + 57., width - 20., 23.),
                self.info
                    .map_or("重设成功后，所有设备都需要重新登录。", |(msg, _)| msg),
                13,
                if self.info.is_some() { p.text } else { p.dim },
            );
        } else {
            c.icon_mark(Rect(w / 2. - 26., y + 33., 52., 52.));
            c.center(
                Rect(x, y + 96., width, 38.),
                if self.verification.is_some() {
                    "注册涟音"
                } else {
                    "登录涟音"
                },
                24,
                p.text,
            );
        }
        let left = x + 36.;
        let bw = width - 72.;
        let top = y + if reset { 110. } else { 179. };
        self.field(c, Rect(left, top, bw, 43.), MAIL, "邮箱地址");
        self.field(
            c,
            Rect(left, top + if reset { 71. } else { 75. }, bw, 43.),
            PASS,
            match self.verification {
                Some(Verification::Register) => "设置密码",
                Some(Verification::Reset) => "新密码",
                None => "密码",
            },
        );
        if reset {
            self.field(c, Rect(left, y + 252., bw, 43.), CONFIRM, "确认新密码");
        }
        if self.verification.is_some() {
            self.field(c, Rect(left, y + 324., bw - 126., 43.), CODE, "验证码");
            let time = self.code_delay();
            let label = if time.is_zero() {
                "获取验证码".to_string()
            } else {
                format!("{} 秒", time.as_secs() + 1)
            };
            self.button(
                c,
                Rect(left + bw - 116., y + 324., 116., 43.),
                &label,
                Code,
                false,
            )
        }
        self.button(
            c,
            Rect(left, y + height - 115., bw, 44.),
            if self.busy {
                "请稍候…"
            } else {
                match self.verification {
                    Some(Verification::Register) => "注册并登录",
                    Some(Verification::Reset) => "重设密码",
                    None => "登录",
                }
            },
            Login,
            true,
        );
        let link = Rect(left, y + height - 60., bw, 36.);
        if self.verification.is_some() {
            self.hitbox(link, Mode(None));
            c.center(link, "返回登录", 14, p.accent);
        } else {
            let register = Rect(left, link.1, bw / 2., link.3);
            let reset = register.shift(bw / 2., 0.);
            self.hitbox(register, Mode(Some(Verification::Register)));
            self.hitbox(reset, Mode(Some(Verification::Reset)));
            c.center(register, "注册账号", 14, p.accent);
            c.center(reset, "重设密码", 14, p.accent);
        }
    }
    fn list(&mut self, c: &Canvas, end: f32) {
        let p = self.p;
        let h = self.h;
        let start = 68.;
        let width = end - start;
        c.fill(Rect(0., 0., 68., h), 0., p.rail);
        c.fill(Rect(start, 0., width - 1., h), 0., p.pane);
        c.fill(Rect(end - 1., 0., 1., h), 0., p.line);
        c.icon_mark(Rect(16., 18., 36., 36.));
        for (i, (tab, icon, name)) in [
            (Tab::Chats, "\u{E8BD}", "消息"),
            (Tab::People, "\u{E716}", "联系人"),
            (Tab::Archive, "\u{E7B8}", "归档"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect(7., 84. + i as f32 * 68., 54., 58.);
            let active = self.tab == tab
                && !matches!(self.pane, Pane::Center | Pane::Devices | Pane::Transfer);
            let hot = self.hitbox(r, Nav(tab));
            if active || hot {
                c.fill(r, 10., if active { p.pane } else { p.hot });
            }
            if active {
                c.fill(Rect(7., r.1 + 17., 3., 24.), 1.5, p.accent)
            }
            let tint = if active { p.accent } else { p.dim };
            c.icon(Rect(r.0, r.1 + 4., 54., 29.), icon, 20, tint);
            c.center(Rect(r.0, r.1 + 33., 54., 18.), name, 11, tint)
        }
        self.center_rail(c);
        self.tool(
            c,
            Rect(14., h - 124., 40., 40.),
            "\u{E713}",
            Panel(Pane::Settings),
        );
        let me = Rect(15., h - 65., 38., 38.);
        self.avatar(c, self.home.uid(), me);
        self.hitbox(me, Panel(Pane::Profile));
        c.fill(Rect(40., h - 40., 14., 14.), 7., p.rail);
        c.fill(
            Rect(42., h - 38., 10., 10.),
            5.,
            if self.online { p.green } else { p.sub },
        );
        let title = match self.tab {
            Tab::Chats => "消息",
            Tab::People => "联系人",
            Tab::Archive => "已归档",
        };
        c.bold(
            Rect(start + 20., 18., width - 100., 36.),
            if self.online { title } else { "连接中…" },
            22,
            p.text,
        );
        self.tool(c, Rect(end - 53., 17., 36., 36.), "\u{E710}", New);
        let search = Rect(start + 16., 68., width - 32., 37.);
        c.fill(
            search,
            8.,
            if self.input.focused() == Some(SEARCH) {
                p.accent
            } else {
                p.line
            },
        );
        c.fill(search.inset(1.), 7., p.pane);
        c.icon(
            Rect(search.0 + 4., search.1, 32., 37.),
            "\u{E721}",
            15,
            p.sub,
        );
        self.input.show(
            SEARCH,
            Rect(search.0 + 36., search.1 + 8., search.2 - 50., 21.),
        );
        let query = self.input.text(SEARCH);
        let rooms = self
            .home
            .rooms(self.tab == Tab::People, self.tab == Tab::Archive, &query);
        let top = if self.tab == Tab::Chats && query.is_empty() && self.center.has_hint() {
            self.recovery_hint(c, Rect(start + 10., 114., width - 20., 60.));
            180.
        } else {
            119.
        };
        let step = 72.;
        self.max_scroll = (rooms.len() as f32 * step + top - h + 8.).max(0.);
        self.scroll = self.scroll.min(self.max_scroll);
        if rooms.is_empty() {
            c.center(
                Rect(start, top + 62., width, 30.),
                if !query.is_empty() {
                    "没有匹配的结果"
                } else if self.tab == Tab::Archive {
                    "没有已归档的会话"
                } else {
                    "暂无会话"
                },
                15,
                p.dim,
            );
            if query.is_empty() && self.tab == Tab::Chats {
                self.button(
                    c,
                    Rect(start + width / 2. - 65., top + 110., 130., 36.),
                    "打开联系人",
                    Nav(Tab::People),
                    false,
                )
            }
        }
        c.clip(Rect(start, top, width, h - top));
        for (i, r) in rooms.into_iter().enumerate() {
            let y = top + i as f32 * step - self.scroll;
            if y + step <= top || y >= h {
                continue;
            }
            let item = Rect(start + 8., y, width - 16., step - 3.);
            let hot = self.hitbox(
                Rect(
                    item.0,
                    y.max(top),
                    item.2,
                    (y + step - 3. - y.max(top)).max(0.),
                ),
                Open(r),
            );
            if self.room == r || hot {
                c.fill(item, 10., if self.room == r { p.selected } else { p.hot })
            }
            self.avatar(c, r, Rect(start + 20., y + 12., 44., 44.));
            let d = self.home.dialog(r);
            let last = self.home.last(r);
            let x = start + 76.;
            c.bold(
                Rect(x, y + 10., end - x - 78., 24.),
                &self.home.name(r),
                15,
                p.text,
            );
            if d.pinned {
                c.icon(Rect(end - 48., y + 10., 30., 22.), "\u{E718}", 14, p.accent)
            } else if let Some(msg) = last {
                c.center(
                    Rect(end - 67., y + 10., 49., 22.),
                    &stamp(msg.created_at),
                    11,
                    p.sub,
                )
            }
            let draft = self
                .edits
                .get(&r)
                .cloned()
                .unwrap_or_else(|| self.home.draft(r));
            let label = if self.tab == Tab::People {
                if let Some(c) = self.home.contact(r).filter(|c| c.state == 1) {
                    if c.target_id == self.home.uid() {
                        "请求添加你为好友".into()
                    } else {
                        "等待对方通过".into()
                    }
                } else if r < 0 {
                    format!("群 ID  {}", r.abs())
                } else {
                    self.home.user(r).map_or("", display_bio).to_owned()
                }
            } else if !draft.is_empty() {
                format!("[草稿]  {draft}")
            } else if self.media.contains_key(&r) {
                "[草稿]  附件".into()
            } else {
                last.map(summary).unwrap_or_else(|| "开始聊天".into())
            };
            c.text(
                Rect(x, y + 36., end - x - 54., 21.),
                &label.replace('\n', " "),
                13,
                if label.starts_with("[草稿]") {
                    p.accent
                } else {
                    p.dim
                },
            );
            let unread = self.home.unread(r);
            if unread > 0 {
                let badge = Rect(end - 47., y + 36., 26., 19.);
                c.fill(badge, 9.5, if d.muted { p.sub } else { p.primary });
                c.center(
                    badge,
                    &if unread > 99 {
                        "99+".into()
                    } else {
                        unread.to_string()
                    },
                    11,
                    0xffffff,
                )
            } else if d.muted {
                c.icon(Rect(end - 48., y + 35., 30., 22.), "\u{E7ED}", 14, p.sub)
            }
        }
        c.pop();
    }

    fn chat(&mut self, c: &Canvas, x: f32, w: f32) {
        let r = self.room;
        let h = self.h;
        let p = self.p;
        c.fill(Rect(x, 0., w, 73.), 0., p.pane);
        c.fill(Rect(x, 73., w, 1.), 0., p.line);
        let mut a = x + 20.;
        if x == 0. {
            self.tool(c, Rect(9., 16., 40., 40.), "\u{E72B}", Back);
            a += 35.
        }
        self.avatar(c, r, Rect(a, 15., 42., 42.));
        let mut tools = x + w - 57.;
        let mut hint = None;
        if let Some(call) = self.call.filter(|call| call.peer == r && call.accepted) {
            tools -= 76.;
            let end = Rect(tools, 19., 68., 34.);
            let hover = self.hitbox(end, HangUp(call.id));
            c.fill(end, 8., if hover { p.selected } else { p.hot });
            c.center(end, "挂断", 14, p.danger);
            hint = Some(if call.video {
                "视频通话中"
            } else {
                "语音通话中"
            });
        } else if self.home.friend(r).is_some() && self.call.is_none() {
            for (video, icon, text) in [
                (true, "\u{E714}", "发起视频通话"),
                (false, "\u{E717}", "发起语音通话"),
            ] {
                tools -= 44.;
                let action = Dial(r, video);
                self.tool(c, Rect(tools, 16., 40., 40.), icon, action);
                if self.hover == Some(action) {
                    hint = Some(text);
                }
            }
        }
        self.hitbox(Rect(a, 10., tools - a - 6., 52.), Panel(Pane::Detail));
        let text_width = tools - a - 64.;
        c.bold(
            Rect(a + 54., 13., text_width, 26.),
            &self.home.name(r),
            17,
            p.text,
        );
        let subtitle = if r == BOT {
            "聊天机器人 · 非端到端加密".into()
        } else if r < 0 {
            format!("{} 位成员 · 非端到端加密", self.members.len())
        } else {
            format!("ID  {r} · 端到端加密")
        };
        let status = self.feedback.subtitle(r, Instant::now());
        c.text(
            Rect(a + 54., 39., text_width, 20.),
            hint.or(status.as_deref()).unwrap_or(&subtitle),
            12,
            if hint.is_some() || status.is_some() {
                p.accent
            } else {
                p.dim
            },
        );
        self.tool(c, Rect(x + w - 57., 16., 40., 40.), "\u{E712}", More);
        let attachment = self.media.get(&r).map(|data| match data {
            Attachment::Bitmap(_) => "剪贴板图片".into(),
            Attachment::File(file) => file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
        });
        let extra = if attachment.is_some() { 38. } else { 0. };
        let foot = h - 142. - extra;
        let composer = Rect(x + 16., foot, w - 32., h - foot - 16.);
        c.fill(composer, 14., p.line);
        c.fill(composer.inset(1.), 13., p.pane);
        self.tool(c, Rect(x + 27., foot + 5., 36., 36.), "\u{E76E}", Emoji);
        self.tool(c, Rect(x + 68., foot + 5., 36., 36.), "\u{E723}", Attach);
        c.text(
            Rect(x + w - 208., foot + 10., 186., 24.),
            "Enter 发送    Shift + Enter 换行",
            12,
            p.sub,
        );
        if let Some(name) = attachment {
            let chip = Rect(x + 32., foot + 42., (w - 80.).min(278.), 31.);
            self.hitbox(chip, PreviewDraft);
            c.fill(chip, 7., p.selected);
            c.text(
                Rect(chip.0 + 10., chip.1, chip.2 - 43., 31.),
                &name,
                13,
                p.accent,
            );
            self.tool(
                c,
                Rect(chip.0 + chip.2 - 31., chip.1, 31., 31.),
                "\u{E711}",
                RemoveMedia,
            )
        }
        self.input
            .show(CHAT, Rect(x + 34., foot + 48. + extra, w - 163., 63.));
        self.button(c, Rect(x + w - 110., h - 69., 78., 37.), "发送", Send, true);
        let top = 75.;
        let bottom = foot - 10.;
        c.clip(Rect(x, top, w, bottom - top));
        let mut y = bottom + self.offset;
        let mut read = vec![];
        let active = self.active() && !self.emoji;
        let max = ((w - 100.) * 0.81).max(90.);
        let mut visible = Vec::new();
        let mut thumbnails = Vec::new();
        for (i, item) in self
            .pending
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, p)| p.send.room == r)
        {
            let text = if item.send.media.is_some() {
                "附件"
            } else {
                &item.send.text
            };
            let (tw, th) = c.measure(text, 15, max);
            y -= th + 47.;
            let bubble = Rect(x + w - tw - 54., y, tw + 26., th + 18.);
            c.fill(bubble, 13., p.mine);
            c.body(
                Rect(bubble.0 + 13., y + 9., tw + 1., th + 1.),
                text,
                15,
                p.text,
            );
            let retry = Rect(x + w - 180., y + th + 17., 157., 24.);
            if item.failed {
                c.center(
                    retry,
                    if item.restored_file {
                        "失败，点击移除后重选"
                    } else {
                        "发送失败，点击重试"
                    },
                    13,
                    p.danger,
                );
                visible.push((retry, Retry(i)))
            } else {
                let label = match item.state {
                    rl::SendState::Accepted => "已受理，等待确认…",
                    rl::SendState::Sent => "已发送",
                    _ => "正在发送…",
                };
                c.center(retry, label, 12, p.dim)
            }
        }
        for m in self.history.iter().rev() {
            let id = message_id(m);
            let mine = m.sender_id == self.home.uid();
            let (content, bw, bh) =
                bubble::ContentView::measure(m, c, max, self.center.missing.contains(&id));
            let author = if r < 0 && !mine { 24. } else { 0. };
            y -= bh + 31.;
            let left = if mine { x + w - bw - 26. } else { x + 68. };
            let bubble = Rect(left, y, bw, bh);
            if y < bottom && y + bh + 25. >= top {
                if !mine {
                    self.avatar(c, m.sender_id, Rect(x + 20., y, 35., 35.));
                    if author > 0. {
                        let name = self
                            .members
                            .iter()
                            .filter_map(|v| v.user.as_ref())
                            .find(|u| u.user_id == m.sender_id)
                            .map(|u| u.nickname.clone())
                            .unwrap_or_else(|| self.home.name(m.sender_id));
                        c.text(Rect(left, y - 23., max, 21.), &name, 12, p.dim)
                    }
                }
                c.fill(bubble.shift(0., 1.), 13., p.shadow);
                c.fill(bubble, 13., if mine { p.mine } else { p.pane });
                let track = content.paint(c, p, &self.bubbles, id, bubble);
                let status = if mine && r > 0 {
                    match &m.author_summary {
                        Some(s) if s.read > 0 => "  ·  已读",
                        Some(s) if s.delivered > 0 => "  ·  已送达",
                        _ => "  ·  已发送",
                    }
                } else {
                    ""
                };
                let label = match m.author_summary {
                    Some(s) if mine && r < 0 => {
                        format!("{} · {}/{} 已读", stamp(m.created_at), s.read, s.recipients)
                    }
                    _ => format!("{}{status}", stamp(m.created_at)),
                };
                let meta = if mine {
                    Rect(x + w - 160., y + bh + 3., 134., 21.)
                } else {
                    Rect(left, y + bh + 3., 80., 21.)
                };
                if mine {
                    c.right(meta, &label, 11, p.sub)
                } else {
                    c.text(meta, &label, 11, p.sub)
                }
                let clipped = Rect(
                    left,
                    y.max(top),
                    bw,
                    ((y + bubble.3).min(bottom) - y.max(top)).max(0.),
                );
                visible.push((clipped, Message(id)));
                if let Some(mut track) = track {
                    let end = (track.1 + track.3).min(bottom);
                    track.1 = track.1.max(top);
                    track.3 = end - track.1;
                    if track.3 > 0. {
                        visible.push((track, Seek(id)));
                    }
                }
                if clipped.3 > 0. && matches!(content, bubble::ContentView::Picture(_)) {
                    thumbnails.push(id);
                }
                if active
                    && !mine
                    && clipped.3 >= bubble.3.min(24.)
                    && m.my_receipt
                        .as_ref()
                        .is_none_or(|receipt| receipt.read_at.is_none())
                    && self.reading.insert(id)
                {
                    read.push(id)
                }
            }
            y -= author;
        }
        self.hits.extend(visible);
        if active && self.preview.is_none() {
            self.thumbnails(&thumbnails);
        }
        if !read.is_empty() {
            self.bridge.send(UserAction::Read(r, read))
        }
        if !self.cursor.is_empty() {
            y -= 44.;
            if y >= top - 10. {
                self.button(
                    c,
                    Rect(x + w / 2. - 82., y, 164., 33.),
                    if self.older {
                        "正在加载…"
                    } else {
                        "加载更早的消息"
                    },
                    Older,
                    false,
                )
            }
        }
        if self.history.is_empty() && self.pending.iter().all(|p| p.send.room != r) {
            c.center(
                Rect(x, (top + bottom) / 2. - 18., w, 36.),
                "发送第一条消息",
                14,
                p.sub,
            )
        }
        self.max_offset = (top + 12. - y + self.offset).max(0.);
        if self.offset > self.max_offset {
            self.offset = self.max_offset;
            invalidate(self.hwnd)
        }
        c.pop();
        if self.offset > 60. {
            self.button(
                c,
                Rect(x + w - 129., bottom - 46., 104., 35.),
                "回到最新",
                Latest,
                false,
            )
        }
        if self.emoji {
            self.draw_picker(c, x, w, foot)
        }
    }
    fn item(&mut self, c: &Canvas, r: Rect, name: &str, value: &str, a: Action) {
        let p = self.p;
        let hot = self.hitbox(r, a);
        c.fill(r, 8., if hot { p.hot } else { p.pane });
        c.text(
            Rect(r.0 + 14., r.1, r.2 - 142., r.3),
            name,
            14,
            if matches!(a, Leave | Logout | Clear) {
                p.danger
            } else {
                p.text
            },
        );
        if !value.is_empty() {
            c.center(Rect(r.0 + r.2 - 140., r.1, 128., r.3), value, 13, p.accent)
        } else {
            c.icon(Rect(r.0 + r.2 - 36., r.1, 32., r.3), "\u{E76C}", 12, p.sub)
        }
    }
    fn panel_view(&mut self, c: &Canvas, x: f32, w: f32) {
        let p = self.p;
        let title = match self.pane {
            Pane::Center => "通知中心",
            Pane::Devices => "设备与安全",
            Pane::Transfer => "同步聊天记录",
            Pane::Detail => "聊天详情",
            Pane::Remark => "设置备注",
            Pane::Manage => "群管理",
            Pane::Settings => "设置",
            Pane::Add => "添加联系人",
            Pane::Create => "创建群聊",
            Pane::Join => "加入群聊",
            Pane::Profile => "个人资料",
            _ => return,
        };
        self.tool(c, Rect(x + 16., 17., 40., 40.), "\u{E72B}", Back);
        c.bold(Rect(x + 66., 16., w - 86., 42.), title, 21, p.text);
        let bw = (w - 56.).min(478.);
        let left = x + (w - bw) / 2.;
        let full = |y| Rect(left, y, bw, 42.);
        let r = if self.pane == Pane::Profile {
            self.home.uid()
        } else {
            self.room
        };
        let d = self.home.dialog(r);
        match self.pane {
            Pane::Center => self.center_view(c, x, w),
            Pane::Devices => self.devices_view(c, x, w),
            Pane::Transfer => self.transfer_view(c, x, w),
            Pane::Settings => {
                let items = [
                    ("个人资料", "", Panel(Pane::Profile)),
                    ("设备与安全", "", Panel(Pane::Devices)),
                    (
                        "外观",
                        match self.settings.theme {
                            1 => "浅色",
                            2 => "深色",
                            _ => "跟随系统",
                        },
                        Theme,
                    ),
                    (
                        "消息通知",
                        if self.settings.silent {
                            "关闭"
                        } else {
                            "开启"
                        },
                        Silent,
                    ),
                    (
                        "显示通知内容",
                        if self.settings.preview {
                            "开启"
                        } else {
                            "关闭"
                        },
                        Previews,
                    ),
                    (
                        "关闭窗口时",
                        if self.settings.close_exits {
                            "退出程序"
                        } else {
                            "最小化到托盘"
                        },
                        Tray,
                    ),
                    (
                        "刷新连接",
                        if self.online {
                            "已连接"
                        } else {
                            "重新连接"
                        },
                        Sync,
                    ),
                    ("清除本地缓存", "", Purge),
                    ("项目开源地址", "GitHub", Link),
                    ("开源许可", "GPL-3.0", License),
                    ("退出登录", "", Logout),
                ];
                let step = ((self.h - 102.) / items.len() as f32).clamp(36., 51.);
                for (i, (key, value, a)) in items.into_iter().enumerate() {
                    self.item(
                        c,
                        Rect(left, 77. + i as f32 * step, bw, step - 3.),
                        key,
                        value,
                        a,
                    )
                }
            }
            Pane::Manage => {
                if let Some(g) = self.home.group(r).filter(|g| g.owner_id == self.home.uid()) {
                    let review = g.join_policy() == rl::JoinPolicy::Approval;
                    let count = g.pending_count;
                    self.avatar(c, r, Rect(x + w / 2. - 36., 80., 72., 72.));
                    self.item(c, full(164.), "修改群头像", "", GroupPhoto);
                    self.field(c, full(250.), FIRST, "群名称");
                    self.button(c, full(304.), "保存群名称", RenameGroup, true);
                    self.item(
                        c,
                        full(366.),
                        "入群审批",
                        if review { "已开启" } else { "已关闭" },
                        ToggleApproval,
                    );
                    if review {
                        self.item(
                            c,
                            full(414.),
                            "待审批申请",
                            &format!("{count} 条"),
                            ReviewGroup,
                        )
                    }
                }
            }
            Pane::Remark => {
                let avatar = Rect(x + w / 2. - 36., 80., 72., 72.);
                self.avatar(c, r, avatar);
                let nickname = self.home.user(r).map_or("", |user| user.nickname.as_str());
                c.center(full(158.), &format!("昵称  {nickname}"), 18, p.text);
                c.center(full(191.), &format!("用户 ID  {r}"), 13, p.dim);
                self.field(c, full(284.), FIRST, "好友备注");
                c.text(
                    full(330.),
                    "仅自己可见，最多 32 个字符。留空保存可清除备注。",
                    12,
                    p.dim,
                );
                self.button(c, full(394.), "保存备注", SaveRemark, true);
            }
            Pane::Profile | Pane::Detail => {
                let editing = self.pane == Pane::Profile;
                let avatar = if editing {
                    Rect(x + w / 2. - 32., 70., 64., 64.)
                } else {
                    Rect(x + w / 2. - 36., 80., 72., 72.)
                };
                self.avatar(c, r, avatar);
                self.hitbox(avatar, Portrait(r));
                if !editing {
                    c.center(full(158.), &self.home.name(r), 19, p.text);
                }
                let id = full(if editing { 137. } else { 191. });
                self.hitbox(id, CopyId(r));
                c.center(
                    id,
                    &format!(
                        "{} ID  {}   ·   复制",
                        if r < 0 { "群" } else { "用户" },
                        r.abs()
                    ),
                    13,
                    p.accent,
                );
                let shift = if self.pane == Pane::Detail {
                    if let Some(user) = self.home.user(r) {
                        let text = public_profile(user);
                        let height = c.measure(&text, 14, bw).1.ceil().max(21.);
                        c.body(Rect(left, 238., bw, height), &text, 14, p.dim);
                        height + 12.
                    } else {
                        0.
                    }
                } else {
                    0.
                };
                let full = |y| Rect(left, y + shift, bw, 42.);
                if self.pane == Pane::Profile {
                    self.button(c, full(182.), "更换头像", Photo, false);
                    self.field(c, full(258.), FIRST, "昵称");
                    self.field(
                        c,
                        full(334.),
                        SECOND,
                        "个签 · 与个人资料一同公开，最多 140 个字符",
                    );
                    self.field(
                        c,
                        full(410.),
                        GENDER,
                        "性别 · 与个人资料一同公开，最多 32 个字符",
                    );
                    self.button(c, full(472.), "保存更改", Nickname, true);
                } else if let Some(contact) = self.home.contact(r).filter(|v| v.state == 1) {
                    if contact.target_id == self.home.uid() {
                        self.button(c, full(251.), "接受好友申请", Decide(true), true);
                        self.button(c, full(306.), "拒绝", Decide(false), false)
                    } else {
                        c.center(full(255.), "等待对方通过申请", 14, p.dim)
                    }
                } else {
                    let offset = if self
                        .home
                        .group(r)
                        .is_some_and(|g| g.owner_id == self.home.uid())
                    {
                        let total = self.home.group(r).map_or(0, |g| g.pending_count);
                        self.item(
                            c,
                            full(241.),
                            "群管理",
                            &format!("{total} 条待审批"),
                            Panel(Pane::Manage),
                        );
                        46.
                    } else if self.home.friend(r).is_some() {
                        let remark = self.home.remark(r).to_owned();
                        self.item(c, full(241.), "设置备注", &remark, Panel(Pane::Remark));
                        46.
                    } else {
                        0.
                    };
                    self.item(
                        c,
                        full(241. + offset),
                        "置顶聊天",
                        if d.pinned { "已置顶" } else { "未置顶" },
                        Pin,
                    );
                    self.item(
                        c,
                        full(287. + offset),
                        "消息免打扰",
                        if d.muted { "开启" } else { "关闭" },
                        Mute,
                    );
                    self.item(
                        c,
                        full(333. + offset),
                        if d.archived {
                            "取消归档"
                        } else {
                            "归档聊天"
                        },
                        "",
                        Archive,
                    );
                    self.item(c, full(379. + offset), "移除会话", "", Hide);
                    if r < 0 {
                        self.item(
                            c,
                            full(425. + offset),
                            if self
                                .home
                                .group(r)
                                .is_some_and(|g| g.owner_id == self.home.uid())
                            {
                                "解散群聊"
                            } else {
                                "退出群聊"
                            },
                            "",
                            Leave,
                        );
                        let names = self
                            .members
                            .iter()
                            .filter_map(|v| v.user.as_ref().map(|u| u.nickname.as_str()))
                            .collect::<Vec<_>>()
                            .join("、");
                        let desc = self
                            .home
                            .group(r)
                            .map(|g| g.description.as_str())
                            .unwrap_or("");
                        c.body(
                            Rect(left, 488. + offset, bw, self.h - 500. - offset),
                            &format!("{desc}\n群成员  ·  {names}"),
                            14,
                            p.dim,
                        )
                    } else if self.home.last(r).is_some() {
                        self.item(c, full(425. + offset), "清空双方聊天记录", "", Clear)
                    }
                }
            }
            Pane::Add | Pane::Join | Pane::Create => {
                self.field(
                    c,
                    full(132.),
                    FIRST,
                    match self.pane {
                        Pane::Add => "用户 ID 或完整邮箱地址",
                        Pane::Create => "群名称",
                        _ => "群 ID",
                    },
                );
                if self.pane == Pane::Create {
                    self.field(c, full(220.), SECOND, "群简介");
                    self.button(c, full(286.), "创建群聊", Create, true)
                } else if self.pane == Pane::Join {
                    self.button(c, full(201.), "加入群聊", Join, true)
                } else {
                    self.button(c, full(201.), "查找用户", Find, true);
                    if let Some(u) = &self.found {
                        let id = u.user_id;
                        c.center(
                            full(283.),
                            &format!("{}   ·   ID {}", u.nickname, id),
                            17,
                            p.text,
                        );
                        let text = public_profile(u);
                        let height = c.measure(&text, 14, bw).1.ceil().max(21.);
                        c.body(Rect(left, 330., bw, height), &text, 14, p.dim);
                        let button = full(352. + height);
                        if id == self.home.uid() {
                            c.center(button, "这是你自己", 14, p.dim)
                        } else if self.home.contact(id).is_some() {
                            self.button(c, button, "打开联系人", Open(id), false)
                        } else {
                            self.button(c, button, "发送好友申请", Request, true)
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
