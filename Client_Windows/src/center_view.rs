use super::*;
use Action::{Center, Panel};

fn icon(platform: i32) -> &'static str {
    match platform {
        1 => "\u{E8EA}",
        6 => "\u{E774}",
        _ => "\u{E7F8}",
    }
}

impl App {
    pub(in crate::app) fn center_rail(&mut self, c: &Canvas) {
        let p = self.p;
        let r = Rect(7., 288., 54., 58.);
        let active = matches!(self.pane, Pane::Center | Pane::Devices | Pane::Transfer);
        let hot = self.hitbox(r, Panel(Pane::Center));
        if active || hot {
            c.fill(r, 10., if active { p.pane } else { p.hot });
        }
        if active {
            c.fill(Rect(7., r.1 + 17., 3., 24.), 1.5, p.accent);
        }
        let tint = if active { p.accent } else { p.dim };
        c.icon(Rect(r.0, r.1 + 4., 54., 29.), "\u{EA8F}", 20, tint);
        c.center(Rect(r.0, r.1 + 33., 54., 18.), "通知", 11, tint);
        let count = self
            .center
            .rows
            .iter()
            .filter(|row| self.center.unseen(row))
            .count();
        if count > 0 {
            let badge = Rect(39., r.1 + 1., 24., 17.);
            c.fill(badge, 8.5, p.danger);
            let number = if count > 99 {
                "99+".into()
            } else {
                count.to_string()
            };
            c.center(badge, &number, 10, p.pane);
        } else if self.center.rows.iter().any(|row| row.pending) {
            c.fill(Rect(43., r.1 + 6., 8., 8.), 4., p.danger);
        }
    }

    pub(in crate::app) fn recovery_hint(&mut self, c: &Canvas, r: Rect) {
        let p = self.p;
        let hot = self.hitbox(r, Panel(Pane::Devices));
        c.fill(r, 9., if hot { p.selected } else { p.hot });
        c.icon(Rect(r.0 + 4., r.1, 36., r.3), "\u{E72E}", 17, p.accent);
        c.bold(
            Rect(r.0 + 41., r.1 + 7., r.2 - 80., 23.),
            "恢复加密聊天记录",
            14,
            p.accent,
        );
        c.text(
            Rect(r.0 + 41., r.1 + 30., r.2 - 80., 22.),
            "向其他设备请求同步",
            12,
            p.dim,
        );
        self.tool(
            c,
            Rect(r.0 + r.2 - 36., r.1 + 13., 32., 34.),
            "\u{E711}",
            Center(Control::Dismiss),
        );
    }

    fn begin_list(&mut self, c: &Canvas, x: f32, w: f32, top: f32, total: f32) -> f32 {
        self.center.limit = (top + total + 14. - self.h).max(0.);
        self.center.scroll = self.center.scroll.min(self.center.limit);
        c.clip(Rect(x, top, w, self.h - top));
        self.center.links.clear();
        top - self.center.scroll
    }

    fn end_list(&mut self, c: &Canvas, first: usize, top: f32, right: f32) {
        c.pop();
        for (rect, _) in &mut self.hits[first..] {
            let bottom = (rect.1 + rect.3).min(self.h);
            rect.1 = rect.1.clamp(top, self.h);
            rect.3 = (bottom - rect.1).max(0.);
        }
        if self.center.limit > 0. {
            let track = self.h - top - 8.;
            let thumb = (track * track / (self.center.limit + track)).max(22.);
            let y = top + (track - thumb) * self.center.scroll / self.center.limit;
            c.fill(Rect(right - 7., y + 4., 3., thumb), 1.5, self.p.line);
        }
    }

    fn ticket_button(&mut self, c: &Canvas, r: Rect, id: String, primary: bool) {
        let slot = self.center.links.len();
        self.center.links.push(id);
        self.button(c, r, "查看详情", Center(Control::Select(slot)), primary);
    }

    pub(in crate::app) fn center_view(&mut self, c: &Canvas, x: f32, w: f32) {
        let p = self.p;
        self.button(
            c,
            Rect(x + w - 125., 20., 105., 36.),
            "设备与安全",
            Panel(Pane::Devices),
            false,
        );
        let width = (w - 36.).min(630.);
        let left = x + (w - width) / 2.;
        let tab = width / 4.;
        for (i, (filter, label)) in [
            (Filter::All, "全部"),
            (Filter::Friends, "好友"),
            (Filter::Groups, "群聊"),
            (Filter::Security, "安全"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect(left + i as f32 * tab, 69., tab, 41.);
            let selected = self.center.filter == filter;
            if self.hitbox(r, Center(Control::Show(filter))) {
                c.fill(r.inset(2.), 8., p.hot);
            }
            c.center(r, label, 14, if selected { p.accent } else { p.dim });
            if selected {
                c.fill(Rect(r.0 + tab / 2. - 15., 107., 30., 3.), 1.5, p.accent);
            }
        }
        let first = self.hits.len();
        let mut layout = Vec::new();
        let mut height = 0.;
        let mut last = None;
        for (index, row) in self.center.rows.iter().enumerate() {
            if self.center.filter != Filter::All && self.center.filter != row.filter {
                continue;
            }
            let at_top = row.pending || self.center.pinned.contains(&row.key);
            let section = last != Some(at_top);
            last = Some(at_top);
            if section {
                height += 36.;
            }
            let h = if row.review.is_some() || row.open.is_some() || row.filter == Filter::Security
            {
                112.
            } else {
                72.
            };
            layout.push((index, section, height, h));
            height += h + 7.;
        }
        let top = 116.;
        let start = self.begin_list(c, x, w, top, height);
        if layout.is_empty() {
            let empty = match self.center.filter {
                Filter::All => "没有新的通知",
                Filter::Friends => "暂无好友申请",
                Filter::Groups => "暂无入群申请",
                Filter::Security => "暂无安全通知",
            };
            c.icon(Rect(left, top + 72., width, 55.), "\u{EA8F}", 34, p.sub);
            c.center(Rect(left, top + 130., width, 28.), empty, 15, p.dim);
        }
        for (index, section, offset, h) in layout {
            let y = start + offset;
            if y + h <= top || y - 36. >= self.h {
                continue;
            }
            let row = self.center.rows[index].clone();
            if section {
                let label = if row.pending || self.center.pinned.contains(&row.key) {
                    "待处理"
                } else {
                    "最近通知"
                };
                c.bold(Rect(left + 5., y - 36., width, 36.), label, 13, p.accent);
            }
            c.fill(Rect(left, y, width, h), 12., p.pane);
            let avatar = Rect(left + 13., y + 14., 42., 42.);
            if row.avatar != 0 {
                self.avatar(c, row.avatar, avatar);
            } else {
                c.fill(avatar, 21., p.selected);
                c.icon(avatar, "\u{E72E}", 18, p.accent);
            }
            c.bold(
                Rect(left + 67., y + 10., width - 136., 24.),
                &row.title,
                15,
                p.text,
            );
            c.text(
                Rect(left + 67., y + 35., width - 82., 23.),
                &row.text,
                13,
                p.dim,
            );
            c.right(
                Rect(left + width - 72., y + 12., 57., 21.),
                &stamp(row.at),
                12,
                p.sub,
            );
            let action = Rect(left + width - 104., y + 65., 90., 34.);
            if self.center.reviewing.is_some() && row.review == self.center.reviewing {
                c.center(action, "处理中…", 14, p.dim);
            } else if let Some(id) = row.review {
                self.button(
                    c,
                    action.shift(-99., 0.),
                    "拒绝",
                    Center(Control::Decide(id, false)),
                    false,
                );
                self.button(c, action, "同意", Center(Control::Decide(id, true)), true);
            } else if let Some(id) = row.ticket {
                self.ticket_button(c, action, id, row.pending);
            } else if let Some(room) = row.open.filter(|&id| self.home.friend(id).is_some()) {
                self.button(c, action, "发送消息", Action::Open(room), false);
            } else if row.filter == Filter::Security {
                self.button(c, action, "查看设备", Panel(Pane::Devices), false);
            }
        }
        self.end_list(c, first, top, x + w);
    }

    pub(in crate::app) fn devices_view(&mut self, c: &Canvas, x: f32, w: f32) {
        let p = self.p;
        let width = (w - 40.).min(514.);
        let left = x + (w - width) / 2.;
        c.bold(Rect(left, 77., width, 29.), "恢复加密聊天记录", 17, p.text);
        c.body(
            Rect(left, 114., width, 59.),
            "选择一台还能阅读历史私聊的设备。在两台设备上核对安全码，然后在原设备上允许同步。",
            14,
            p.dim,
        );
        if !self.online || self.center.unavailable || self.center.security.platform == 0 {
            c.center(
                Rect(left, 200., width, 33.),
                "暂时无法获取设备列表",
                15,
                p.dim,
            );
            self.button(
                c,
                Rect(left + width / 2. - 58., 247., 116., 37.),
                "刷新连接",
                Action::Sync,
                true,
            );
            return;
        }
        let state = &self.center.security;
        let mut devices = state.devices.clone();
        devices.sort_by_key(|d| (d.platform != state.platform, std::cmp::Reverse(d.login_ms)));
        let platform_id = state.platform;
        let current = state
            .tickets
            .iter()
            .find(|t| t.target == platform_id && matches!(t.state, 1 | 2))
            .map(|t| (t.source, t.id.clone()));
        let first = self.hits.len();
        let top = 176.;
        let alone = devices.iter().all(|d| d.platform == platform_id);
        let total = devices.len() as f32 * 85. + if alone { 80. } else { 0. };
        let mut y = self.begin_list(c, x, w, top, total);
        for d in devices {
            c.fill(Rect(left, y, width, 76.), 11., p.pane);
            c.icon(
                Rect(left + 9., y + 14., 45., 44.),
                icon(d.platform),
                22,
                p.accent,
            );
            c.bold(
                Rect(left + 58., y + 13., width - 164., 24.),
                platform(d.platform),
                15,
                p.text,
            );
            c.text(
                Rect(left + 58., y + 38., width - 165., 23.),
                &format!("登录于 {}", stamp(d.login_ms)),
                13,
                p.dim,
            );
            let action = Rect(left + width - 106., y + 20., 92., 36.);
            if d.platform == platform_id {
                c.center(action, "当前设备", 13, p.dim);
            } else if let Some((source, id)) = &current {
                if *source == d.platform {
                    self.ticket_button(c, action, id.clone(), true);
                }
            } else if !self.center.busy {
                self.button(
                    c,
                    action,
                    "请求同步",
                    Center(Control::Request(d.platform)),
                    true,
                );
            }
            y += 85.;
        }
        if alone {
            c.body(
                Rect(left + 5., y + 8., width - 10., 72.),
                "没有其他已登录设备。若原设备已经退出登录，无法通过此方式恢复过去的私聊。",
                14,
                p.dim,
            );
        }
        self.end_list(c, first, top, x + w);
    }

    pub(in crate::app) fn transfer_view(&mut self, c: &Canvas, x: f32, w: f32) {
        let p = self.p;
        let width = (w - 48.).min(465.);
        let left = x + (w - width) / 2.;
        let full = |y| Rect(left, y, width, 40.);
        let Some(ticket) = self.center.selected().cloned() else {
            c.center(full(178.), "请求已失效，请返回通知中心。", 15, p.dim);
            return;
        };
        let incoming = ticket.source == self.center.security.platform;
        let other = if incoming {
            ticket.target
        } else {
            ticket.source
        };
        c.icon(full(76.), icon(other), 30, p.accent);
        c.center(full(121.), platform(other), 18, p.text);
        let exporting = self.center.active.as_ref() == Some(&ticket.id);
        c.center(
            full(154.),
            &progress(&ticket, incoming, exporting),
            14,
            p.dim,
        );
        if !matches!(ticket.state, 1 | 2) {
            self.button(c, full(245.), "完成", Action::Back, true);
            return;
        }
        if !self.online || self.center.unavailable || ticket.code.is_empty() {
            c.center(full(210.), "暂时无法核对安全码", 15, p.dim);
            self.button(c, full(266.), "刷新连接", Action::Sync, true);
            return;
        }
        c.fill(Rect(left, 207., width, 85.), 13., p.selected);
        c.center(full(216.), &ticket.code, 24, p.accent);
        c.center(
            full(249.),
            &format!("安全码  ·  {} 前有效", stamp(ticket.expires_ms)),
            12,
            p.dim,
        );
        let instruction = if exporting {
            "同步会在后台继续，请保持连接。停止同步无法收回已同步的内容。"
        } else if incoming {
            "允许后，对方设备将能阅读过去的私聊。请亲自核对两台设备上的安全码，不一致时请拒绝。"
        } else {
            "请在原设备打开「通知中心 → 安全」，核对两台设备上的安全码后允许同步。"
        };
        c.body(Rect(left, 308., width, 64.), instruction, 14, p.dim);
        if self.center.busy {
            c.center(full(394.), "正在处理…", 14, p.dim);
            return;
        }
        if self.center.active.is_some() && !exporting {
            c.center(full(390.), "请等待当前设备同步完成。", 14, p.dim);
        } else if incoming && !exporting {
            let checked = self.center.checked;
            let label = if checked {
                "✓  两台设备上的安全码一致"
            } else {
                "□  两台设备上的安全码一致"
            };
            self.button(c, full(375.), label, Center(Control::Match), false);
            let half = Rect(left, 430., (width - 10.) / 2., 41.);
            self.button(c, half, "拒绝", Center(Control::Review(false)), false);
            let confirm = half.shift(half.2 + 10., 0.);
            if checked {
                self.button(c, confirm, "允许同步", Center(Control::Review(true)), true);
            } else {
                c.fill(confirm, 8., p.line);
                c.center(confirm, "允许同步", 14, p.sub);
            }
        } else {
            let cancel = if !incoming {
                "取消请求"
            } else {
                "停止同步"
            };
            self.button(c, full(390.), cancel, Center(Control::Review(false)), false);
        }
    }
}
