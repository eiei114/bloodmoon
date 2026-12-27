//! sakusaku launcher, Rust + gpui: the PC list, the app list and the settings page.
//! Round 2 of the rewrite relay, ported from ui-blood/app.blood. The rules live in the skui-model
//! crate; this file only draws the state and carries out the effects the model asks for.
//! Starting a stream replaces this process with the viewer (sk-view), which starts it again at the end.
use gpui::{
    div, prelude::*, px, rgb, rgba, size, App, Bounds, ClickEvent, Context, Div, ElementId, FocusHandle, FontWeight,
    KeyDownEvent, Stateful, TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;
use skui_model::*;
use std::time::Duration;

/// The C core shared with the Blood launcher (shim/sk_monitor.c).
mod core {
    use skui_model::{Answer, Host};
    const RECORD: usize = 72;
    extern "C" {
        fn sk_mon_open(key_path: *const u8, len: usize) -> i32;
        fn sk_mon_ping(slot: i32, host: *const u8, len: usize);
        fn sk_mon_poll(out: *mut u8, cap_bytes: usize) -> i32;
    }
    pub fn open() -> bool { unsafe { sk_mon_open(std::ptr::null(), 0) == 0 } }
    pub fn ask(hosts: &[Host]) {
        for (i, h) in hosts.iter().enumerate().take(32) {
            unsafe { sk_mon_ping(i as i32, h.addr.as_ptr(), h.addr.len()) };
        }
    }
    pub fn answers() -> Vec<Answer> {
        let mut buf = [0u8; RECORD * 16];
        let n = unsafe { sk_mon_poll(buf.as_mut_ptr(), buf.len()) }.max(0) as usize;
        (0..n).map(|i| {
            let r = &buf[i * RECORD..(i + 1) * RECORD];
            let len = (r[6] as usize).min(64);
            Answer { slot: r[0] as usize, busy: r[1] != 0, name: String::from_utf8_lossy(&r[8..8 + len]).into_owned() }
        }).collect()
    }
}

fn conf_path(home: &str) -> String { format!("{home}/.config/sakusaku/client.conf") }

fn save(s: &State, home: &str) {
    let _ = std::fs::create_dir_all(format!("{home}/.config/sakusaku"));
    let _ = std::fs::write(conf_path(home), render_conf(s));
}

/// Replaces this process with the viewer. Returns only when that failed, with the reason.
fn launch(s: &State, home: &str, self_path: &str) -> String {
    use std::os::unix::process::CommandExt;
    let viewer = std::env::var("SAKUSAKU_VIEW").unwrap_or_else(|_| format!("{home}/Projects/sakusaku-stream/core/sk-view"));
    let args = launch_args(s, self_path);
    if args.is_empty() { return "No PC selected".to_string(); }
    let err = std::process::Command::new(&viewer).arg0(&args[0]).args(&args[1..]).exec();
    format!("Could not start the viewer at {viewer} ({err})")
}

struct Launcher {
    state: State,
    focus: FocusHandle,
    home: String,
    self_path: String,
}

impl Launcher {
    fn dispatch(&mut self, msg: Msg, cx: &mut Context<Self>) {
        for effect in update(&mut self.state, msg) {
            match effect {
                Effect::Ask => {
                    core::ask(&self.state.hosts);
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(250)).await;
                        let _ = this.update(cx, |this, cx| this.dispatch(Msg::Answers(core::answers()), cx));
                    })
                    .detach();
                }
                Effect::Save => save(&self.state, &self.home),
                Effect::Launch => {
                    let why = launch(&self.state, &self.home, &self.self_path);
                    self.state.note = why;
                }
            }
        }
        cx.notify();
    }

    fn key(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let command = ks.modifiers.control || ks.modifiers.platform;
        if self.state.adding {
            match ks.key.as_str() {
                "escape" => self.dispatch(Msg::CancelAdd, cx),
                "enter" => self.dispatch(Msg::ConfirmAdd, cx),
                "backspace" => {
                    let mut t = self.state.add_text.clone();
                    t.pop();
                    self.dispatch(Msg::AddText(t), cx);
                }
                "v" if command => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        let line = text.lines().next().unwrap_or("").trim().to_string();
                        self.dispatch(Msg::AddText(format!("{}{}", self.state.add_text, line)), cx);
                    }
                }
                _ if command => {}
                _ => {
                    if let Some(ch) = ks.key_char.as_ref().filter(|c| c.chars().all(|c| !c.is_control())) {
                        self.dispatch(Msg::AddText(format!("{}{}", self.state.add_text, ch)), cx);
                    }
                }
            }
        } else if self.state.deleting {
            match ks.key.as_str() {
                "escape" => self.dispatch(Msg::CancelDelete, cx),
                "enter" => self.dispatch(Msg::ConfirmDelete, cx),
                _ => {}
            }
        } else if ks.key == "escape" && self.state.page != Page::Computers {
            self.dispatch(Msg::Back, cx);
        }
    }
}

// ---- drawing ----

const WHITE: u32 = 0xffffff;
const MUTED: u32 = 0xb0b0b0;

fn clickable(id: impl Into<ElementId>, msg: Msg, cx: &mut Context<Launcher>) -> Stateful<Div> {
    div().id(id).cursor_pointer().on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
        cx.stop_propagation();
        this.dispatch(msg.clone(), cx);
    }))
}

fn bar_button(id: impl Into<ElementId>, label: &str, msg: Msg, cx: &mut Context<Launcher>) -> Stateful<Div> {
    clickable(id, msg, cx)
        .px(px(12.)).py(px(7.)).rounded(px(6.))
        .text_size(px(14.)).font_weight(FontWeight::MEDIUM)
        .hover(|s| s.bg(rgba(0xffffff1a)))
        .active(|s| s.bg(rgba(0xffffff2e)))
        .child(label.to_string())
}

fn monitor(color: u32, scale: f32) -> Div {
    div().flex().flex_col().items_center()
        .child(div().w(px(84. * scale)).h(px(54. * scale)).rounded(px(5. * scale)).border(px(3. * scale)).border_color(rgb(color)))
        .child(div().w(px(8. * scale)).h(px(9. * scale)).bg(rgb(color)))
        .child(div().w(px(40. * scale)).h(px(4. * scale)).rounded(px(1.)).bg(rgb(color)))
}

fn tile(id: impl Into<ElementId>, msg: Msg, cx: &mut Context<Launcher>) -> Stateful<Div> {
    clickable(id, msg, cx)
        .flex().flex_col().items_center().px(px(12.)).py(px(18.)).rounded(px(10.))
        .hover(|s| s.bg(rgba(0xffffff12)))
        .active(|s| s.bg(rgba(0xffffff21)))
}

fn dialog_button(id: impl Into<ElementId>, label: &str, primary: bool, msg: Msg, cx: &mut Context<Launcher>) -> Stateful<Div> {
    let base = clickable(id, msg, cx).px(px(14.)).py(px(7.)).rounded(px(6.)).text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(label.to_string());
    if primary { base.bg(rgb(0xe5484d)).hover(|s| s.bg(rgb(0xf2555a))) } else { base.border_1().border_color(rgba(0xffffff33)).hover(|s| s.bg(rgba(0xffffff14))) }
}

impl Launcher {
    fn top_bar(&self, cx: &mut Context<Self>) -> Div {
        let s = &self.state;
        div().flex().items_center().gap(px(8.)).px(px(16.)).py(px(10.)).bg(rgb(0x424242))
            .when(s.page != Page::Computers, |d| d.child(bar_button("back", "\u{2190}", Msg::Back, cx)))
            .child(div().text_size(px(20.)).font_weight(FontWeight::MEDIUM).child(s.title()))
            .child(div().flex_1())
            .when(s.page != Page::Settings, |d| d.child(bar_button("refresh", "Refresh", Msg::Refresh, cx)))
            .when(s.page == Page::Computers, |d| d.child(bar_button("add", "+ Add PC", Msg::ShowAdd, cx)))
            .when(s.page != Page::Settings, |d| d.child(bar_button("settings", "Settings", Msg::OpenSettings, cx)))
    }

    fn computers(&self, cx: &mut Context<Self>) -> Div {
        let s = &self.state;
        if s.hosts.is_empty() {
            return div().size_full().flex().flex_col().items_center().justify_center().gap(px(10.))
                .child(monitor(0x757575, 1.0))
                .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child("No PCs yet. Add one with \"+ Add PC\"."));
        }
        let mut grid = div().grid().grid_cols(4).gap(px(12.));
        for (i, h) in s.hosts.iter().enumerate() {
            let status = s.status(i);
            let (label, dot) = match status {
                Status::Offline => ("Offline", 0x9e9e9e),
                Status::Streaming => ("Streaming", 0xffb300),
                Status::Online => ("Online", 0x4caf50),
            };
            grid = grid.child(
                tile(("pc", i), Msg::OpenHost(i), cx).gap(px(8.))
                    .child(monitor(if status == Status::Offline { 0x8a8a8a } else { WHITE }, 1.0))
                    .child(div().text_size(px(16.)).font_weight(FontWeight::MEDIUM).child(h.name.clone()))
                    .child(div().flex().items_center().gap(px(6.))
                        .child(div().size(px(8.)).rounded_full().bg(rgb(dot)))
                        .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child(label)))
                    .child(bar_button(("remove", i), "Remove", Msg::AskDelete(i), cx)),
            );
        }
        grid
    }

    fn apps(&self, cx: &mut Context<Self>) -> Div {
        let s = &self.state;
        let up = s.status(s.sel) != Status::Offline;
        div().flex().flex_col().gap(px(16.))
            .child(div().grid().grid_cols(4).gap(px(12.)).child(
                tile("desktop", Msg::Launch, cx).gap(px(10.))
                    .child(div().w(px(150.)).h(px(200.)).rounded(px(8.)).bg(rgb(0x37474f)).flex().items_center().justify_center().child(monitor(0xeceff1, 1.1)))
                    .child(div().text_size(px(16.)).font_weight(FontWeight::MEDIUM).child("Desktop"))
                    .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child(if up { "Click to start" } else { "PC is offline" })),
            ))
            .when(!s.note.is_empty(), |d| d.child(div().text_size(px(13.)).text_color(rgb(MUTED)).child(s.note.clone())))
    }

    fn setting(&self, key: &'static str, label: &str, labels: &[&str], choice: usize, width: f32, pick: fn(usize) -> Msg, cx: &mut Context<Self>) -> Div {
        let mut seg = div().flex().w(px(width)).p(px(2.)).rounded(px(8.)).bg(rgb(0x1c1c1c));
        for (i, text) in labels.iter().enumerate() {
            seg = seg.child(
                clickable((key, i), pick(i), cx)
                    .flex_1().flex().justify_center().py(px(5.)).rounded(px(6.)).text_size(px(13.))
                    .text_color(rgb(if i == choice { WHITE } else { MUTED }))
                    .when(i == choice, |d| d.bg(rgb(0x3d3d3d)))
                    .when(i != choice, |d| d.hover(|s| s.bg(rgba(0xffffff0f))))
                    .child(text.to_string()),
            );
        }
        div().flex().items_center().gap(px(12.))
            .child(div().text_size(px(15.)).child(label.to_string()))
            .child(div().flex_1())
            .child(seg)
    }

    fn settings(&self, cx: &mut Context<Self>) -> Div {
        let s = &self.state;
        div().max_w(px(720.)).flex().flex_col().gap(px(14.)).p(px(18.)).rounded(px(10.)).bg(rgb(0x3a3a3a))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MUTED)).child("BASIC SETTINGS"))
            .child(self.setting("size", "Resolution", &SIZES, s.size_ix, 440., Msg::SetSize, cx))
            .child(self.setting("fps", "Frame rate", &FPS, s.fps_ix, 220., Msg::SetFps, cx))
            .child(self.setting("rate", "Video bitrate", &RATE_LABELS, s.rate_ix, 440., Msg::SetRate, cx))
            .child(self.setting("mode", "Display mode", &MODES, s.mode_ix, 260., Msg::SetMode, cx))
            .child(self.setting("decoder", "Video decoder", &DECODERS, s.decoder_ix, 260., Msg::SetDecoder, cx))
            .child(self.setting("sound", "Sound", &SOUNDS, s.sound_ix, 260., Msg::SetSound, cx))
            .child(self.setting("speakers", "Host speakers", &SPEAKERS, s.speakers_ix, 260., Msg::SetSpeakers, cx))
    }

    fn dialog(&self, title: &str, hint: String, field: Option<String>, ok: (&str, Msg), cancel: Msg, cx: &mut Context<Self>) -> Stateful<Div> {
        let panel = div().id("panel").occlude().w(px(440.)).flex().flex_col().gap(px(12.)).p(px(18.)).rounded(px(10.))
            .bg(rgb(0x1f1f1f)).border_1().border_color(rgba(0xffffff26))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
            .child(div().text_size(px(14.)).text_color(rgb(0xd0d0d0)).child(hint))
            .when_some(field, |d, text| {
                d.child(div().h(px(34.)).px(px(10.)).flex().items_center().rounded(px(6.)).bg(rgb(0x2b2b2b)).border_1().border_color(rgba(0xffffff33))
                    .child(format!("{text}\u{2502}")))
            })
            .child(div().flex().justify_end().gap(px(8.))
                .child(dialog_button("cancel", "Cancel", false, cancel.clone(), cx))
                .child(dialog_button("ok", ok.0, true, ok.1, cx)));
        clickable("scrim", cancel, cx).cursor_default()
            .absolute().top_0().left_0().size_full().occlude().flex().items_center().justify_center().bg(rgba(0x0000008f))
            .child(panel)
    }
}

impl Render for Launcher {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = match self.state.page {
            Page::Computers => self.computers(cx),
            Page::Apps => self.apps(cx),
            Page::Settings => self.settings(cx),
        };
        let add = self.state.adding.then(|| {
            self.dialog("Add PC", "IP address or host name of the PC running sk-send".to_string(), Some(self.state.add_text.clone()), ("Add", Msg::ConfirmAdd), Msg::CancelAdd, cx)
        });
        let delete = self.state.deleting.then(|| {
            let name = self.state.hosts.get(self.state.sel).map(|h| h.name.clone()).unwrap_or_default();
            self.dialog("Remove PC", format!("Remove {name} from the list?"), None, ("Remove", Msg::ConfirmDelete), Msg::CancelDelete, cx)
        });
        div().id("root").track_focus(&self.focus).on_key_down(cx.listener(Self::key))
            .relative().size_full().flex().flex_col().bg(rgb(0x303030)).text_color(rgb(WHITE)).text_size(px(14.))
            .child(self.top_bar(cx))
            .child(div().flex_1().p(px(20.)).child(page))
            .children(add)
            .children(delete)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let home = std::env::var("HOME").unwrap_or_default();
    let self_path = std::env::var("SAKUSAKU_UI").ok()
        .or_else(|| std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let mut state = State::default();
    parse_conf(&std::fs::read_to_string(conf_path(&home)).unwrap_or_default(), &mut state);
    let launch_now = apply_args(&mut state, &args);
    if !core::open() { state.note = "Key file ~/.config/sakusaku/key is missing or invalid".to_string(); }
    if launch_now.is_some() { state.note = launch(&state, &home, &self_path); }
    // Ask the hosts before the window opens, so the first frame already shows who is up.
    update(&mut state, Msg::Refresh);
    core::ask(&state.hosts);
    std::thread::sleep(Duration::from_millis(150));
    if update(&mut state, Msg::Answers(core::answers())).contains(&Effect::Save) { save(&state, &home); }

    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1024.), px(640.)), cx);
        cx.on_window_closed(|cx, _| { if cx.windows().is_empty() { cx.quit(); } }).detach();
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("sakusaku".into()), ..Default::default() }),
                app_id: Some("dev.sakusaku.launcher".to_string()),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    focus.focus(window, cx);
                    Launcher { state, focus, home, self_path }
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
