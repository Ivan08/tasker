use super::*;
use std::process::{Command, Stdio};
use tasker::lang::tr;

pub(super) const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Site {
    Repository,
    Author,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Op {
    Show,
    Open(Site),
}

impl Site {
    pub(super) const ALL: [Self; 2] = [Self::Repository, Self::Author];

    pub(super) fn url(self) -> &'static str {
        match self {
            Self::Repository => env!("CARGO_PKG_REPOSITORY"),
            Self::Author => "https://veresk.site",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Repository => "GitHub",
            Self::Author => tr("Автор"),
        }
    }
    fn icon(self) -> Icon {
        match self {
            Self::Repository => Icon::Code,
            Self::Author => Icon::User,
        }
    }
}

/// Closing section of the options menu.
pub(super) fn menu_items() -> [Item; 3] {
    [
        Item::sep(),
        Item::new(tr("Горячие клавиши   F1"), Cmd::Window(WindowOp::Help)).icon(Icon::Keyboard),
        Item::new(
            tr("О приложении"),
            Cmd::Window(WindowOp::Extra(ExtraOp::About(Op::Show))),
        )
        .icon(Icon::Info),
    ]
}

pub(super) fn copy_text() -> String {
    let [repository, author] = Site::ALL.map(Site::url);
    format!("Tasker {VERSION}\n{repository}\n{author}")
}

impl App {
    pub(super) fn about_command(&mut self, op: Op) {
        match op {
            Op::Show => self.dialog = Some(Dialog::Info(InfoPage::About)),
            Op::Open(site) => self.open_site(site),
        }
    }

    fn open_site(&mut self, site: Site) {
        let child = Command::new("xdg-open")
            .arg(site.url())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match child {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(e) => self.notice(
                tasker::local_format!(
                    "Не удалось открыть ссылку · {e}",
                    "Could not open the link · {e}"
                ),
                true,
            ),
        }
    }

    pub(super) fn about(&mut self, c: &mut Canvas, r: Rect, body: Rect) {
        let t = c.t;
        c.icon(Icon::Mark, rect(body.x, body.y, 46, 46), 0);
        let title = body.with_x(body.x + 60, body.w - 60);
        c.strong(title.with_y(body.y, 24), "Tasker", 18, t.text);
        c.left(
            title.with_y(body.y + 25, 20),
            &tasker::local_format!("Версия {VERSION}", "Version {VERSION}"),
            13,
            t.muted,
        );
        for (i, site) in Site::ALL.into_iter().enumerate() {
            self.site_row(c, body.with_y(body.y + 64 + i as i32 * 46, 40), site);
        }
        self.button(
            c,
            rect(r.right() - 110, r.bottom() - 53, 110, 33),
            Control::new(tr("Закрыть"), Cmd::Dialog(DialogOp::Cancel)).active(true),
        );
    }

    fn site_row(&mut self, c: &mut Canvas, row: Rect, site: Site) {
        let t = c.t;
        let hot = self.hit(
            row,
            Cmd::Window(WindowOp::Extra(ExtraOp::About(Op::Open(site)))),
            tr("Открыть в браузере"),
        );
        c.round(row, 6, if hot { t.hover } else { t.raised });
        c.icon(
            site.icon(),
            rect(row.x + 12, row.mid() - 8, 16, 16),
            t.muted,
        );
        c.strong(row.with_x(row.x + 40, 90), site.label(), 13, t.label);
        let address = site.url().trim_start_matches("https://");
        c.right(row.with_x(row.x + 130, row.w - 142), address, 13, t.accent);
    }
}
