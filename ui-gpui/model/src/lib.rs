//! Launcher logic without any window: the state, the messages, and what each message does.
//! Ported from ui-blood/app.blood (round 1). Two things changed on the way:
//!   * `update` no longer talks to the network or the disk itself. It returns the effects it wants,
//!     and the window code carries them out, so every rule here is covered by plain unit tests.
//!   * A host keeps its last known state while a new answer is on its way. The Blood version showed
//!     every PC as offline for a quarter of a second after each refresh.

pub const SIZES: [&str; 4] = ["1280x832", "1512x982", "1920x1248", "3024x1964"];
pub const SIZE_W: [u64; 4] = [1280, 1512, 1920, 3024];
pub const SIZE_H: [u64; 4] = [832, 982, 1248, 1964];
pub const FPS: [&str; 3] = ["30", "60", "120"];
pub const RATES: [&str; 4] = ["5000", "10000", "20000", "40000"];
pub const RATE_LABELS: [&str; 4] = ["5 Mbps", "10 Mbps", "20 Mbps", "40 Mbps"];
pub const MODES: [&str; 2] = ["Windowed", "Fullscreen"];
pub const DECODERS: [&str; 2] = ["Hardware", "Software"];
pub const SOUNDS: [&str; 2] = ["On", "Off"];
pub const SPEAKERS: [&str; 2] = ["On", "Muted"];
pub const MAX_HOSTS: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub addr: String,
    /// The ask round in which this host last answered (0 = never).
    pub seen_round: u64,
    pub busy: bool,
}

impl Host {
    pub fn new(name: &str, addr: &str) -> Host { Host { name: name.to_string(), addr: addr.to_string(), seen_round: 0, busy: false } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page { Computers, Apps, Settings }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status { Offline, Online, Streaming }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub hosts: Vec<Host>,
    pub page: Page,
    pub sel: usize,
    pub adding: bool,
    pub add_text: String,
    pub deleting: bool,
    pub size_ix: usize,
    pub fps_ix: usize,
    pub rate_ix: usize,
    pub mode_ix: usize,
    pub decoder_ix: usize,
    pub sound_ix: usize,
    /// The host's own speakers while streaming.
    pub speakers_ix: usize,
    /// Counts the asks sent so far; answers are filed under the round they belong to.
    pub round: u64,
    /// True between an ask and the moment its answers are read.
    pub waiting: bool,
    pub note: String,
}

impl Default for State {
    fn default() -> State {
        State {
            hosts: Vec::new(), page: Page::Computers, sel: 0, adding: false, add_text: String::new(), deleting: false,
            size_ix: 0, fps_ix: 1, rate_ix: 1, mode_ix: 0, decoder_ix: 0, sound_ix: 0, speakers_ix: 0, round: 0, waiting: false, note: String::new(),
        }
    }
}

/// One host's answer to an ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer { pub slot: usize, pub busy: bool, pub name: String }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Refresh,
    Answers(Vec<Answer>),
    OpenHost(usize),
    Back,
    OpenSettings,
    ShowAdd,
    CancelAdd,
    AddText(String),
    ConfirmAdd,
    AskDelete(usize),
    ConfirmDelete,
    CancelDelete,
    Launch,
    LaunchFailed(String),
    SetSize(usize),
    SetFps(usize),
    SetRate(usize),
    SetMode(usize),
    SetDecoder(usize),
    SetSound(usize),
    SetSpeakers(usize),
}

/// What the window code must do after a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Ask every host whether it is up, then deliver `Msg::Answers` a moment later.
    Ask,
    /// Write the settings file.
    Save,
    /// Replace this process with the viewer for the selected host.
    Launch,
}

impl State {
    pub fn status(&self, i: usize) -> Status {
        let Some(h) = self.hosts.get(i) else { return Status::Offline };
        let current = h.seen_round != 0 && (h.seen_round == self.round || (self.waiting && h.seen_round + 1 == self.round));
        if !current { Status::Offline } else if h.busy { Status::Streaming } else { Status::Online }
    }

    pub fn title(&self) -> String {
        match self.page {
            Page::Computers => "Computers".to_string(),
            Page::Settings => "Settings".to_string(),
            Page::Apps => self.hosts.get(self.sel).map(|h| h.name.clone()).unwrap_or_else(|| "Apps".to_string()),
        }
    }

    fn ask(&mut self, out: &mut Vec<Effect>) {
        self.round += 1;
        self.waiting = true;
        out.push(Effect::Ask);
    }
}

fn set(ix: &mut usize, value: usize, limit: usize, out: &mut Vec<Effect>) {
    if value < limit && *ix != value { *ix = value; out.push(Effect::Save); }
}

pub fn update(s: &mut State, msg: Msg) -> Vec<Effect> {
    let mut out = Vec::new();
    match msg {
        Msg::Refresh => s.ask(&mut out),
        Msg::Answers(list) => {
            for a in list {
                let Some(h) = s.hosts.get_mut(a.slot) else { continue };
                h.seen_round = s.round;
                h.busy = a.busy;
                // A PC added by address takes the name it reports; a name the user chose stays.
                if !a.name.is_empty() && h.name == h.addr { h.name = a.name; out.push(Effect::Save); }
            }
            s.waiting = false;
            out.dedup();
        }
        Msg::OpenHost(i) => {
            if i < s.hosts.len() { s.sel = i; s.page = Page::Apps; s.note.clear(); s.ask(&mut out); }
        }
        Msg::Back => { s.page = Page::Computers; s.ask(&mut out); }
        Msg::OpenSettings => s.page = Page::Settings,
        Msg::ShowAdd => { s.adding = true; s.add_text.clear(); }
        Msg::CancelAdd => s.adding = false,
        Msg::AddText(t) => s.add_text = t,
        Msg::ConfirmAdd => {
            let addr = s.add_text.trim().to_string();
            if !addr.is_empty() && !addr.contains('|') && s.hosts.len() < MAX_HOSTS {
                s.hosts.push(Host::new(&addr, &addr));
                out.push(Effect::Save);
                s.ask(&mut out);
            }
            s.adding = false;
        }
        Msg::AskDelete(i) => {
            if i < s.hosts.len() { s.sel = i; s.deleting = true; }
        }
        Msg::CancelDelete => s.deleting = false,
        Msg::ConfirmDelete => {
            if s.sel < s.hosts.len() {
                s.hosts.remove(s.sel);
                out.push(Effect::Save);
                // Slots moved: the old answers no longer line up, so ask again.
                s.ask(&mut out);
            }
            s.deleting = false;
            s.sel = 0;
            s.page = Page::Computers;
        }
        Msg::Launch => {
            if s.sel < s.hosts.len() { out.push(Effect::Launch); } else { s.note = "No PC selected".to_string(); }
        }
        Msg::LaunchFailed(why) => s.note = why,
        Msg::SetSize(i) => set(&mut s.size_ix, i, SIZES.len(), &mut out),
        Msg::SetFps(i) => set(&mut s.fps_ix, i, FPS.len(), &mut out),
        Msg::SetRate(i) => set(&mut s.rate_ix, i, RATES.len(), &mut out),
        Msg::SetMode(i) => set(&mut s.mode_ix, i, MODES.len(), &mut out),
        Msg::SetDecoder(i) => set(&mut s.decoder_ix, i, DECODERS.len(), &mut out),
        Msg::SetSound(i) => set(&mut s.sound_ix, i, SOUNDS.len(), &mut out),
        Msg::SetSpeakers(i) => set(&mut s.speakers_ix, i, SPEAKERS.len(), &mut out),
    }
    out
}

// ---- settings file: ~/.config/sakusaku/client.conf, one key=value per line ----

fn index_or(text: &str, limit: usize, fallback: usize) -> usize {
    match text.trim().parse::<usize>() { Ok(n) if n < limit => n, _ => fallback }
}

pub fn parse_conf(text: &str, s: &mut State) {
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "host" => {
                if let Some((name, addr)) = v.split_once('|') {
                    if !addr.is_empty() && s.hosts.len() < MAX_HOSTS { s.hosts.push(Host::new(name, addr)); }
                }
            }
            "size" => s.size_ix = index_or(v, SIZES.len(), 0),
            "fps" => s.fps_ix = index_or(v, FPS.len(), 1),
            "rate" => s.rate_ix = index_or(v, RATES.len(), 1),
            "mode" => s.mode_ix = index_or(v, MODES.len(), 0),
            "decoder" => s.decoder_ix = index_or(v, DECODERS.len(), 0),
            "sound" => s.sound_ix = index_or(v, SOUNDS.len(), 0),
            "speakers" => s.speakers_ix = index_or(v, SPEAKERS.len(), 0),
            _ => {}
        }
    }
}

pub fn render_conf(s: &State) -> String {
    let mut out = String::new();
    for h in &s.hosts { out.push_str(&format!("host={}|{}\n", h.name, h.addr)); }
    out.push_str(&format!("size={}\nfps={}\nrate={}\nmode={}\ndecoder={}\nsound={}\nspeakers={}\n", s.size_ix, s.fps_ix, s.rate_ix, s.mode_ix, s.decoder_ix, s.sound_ix, s.speakers_ix));
    out
}

/// argv for the viewer (argv[0] included). `self_path` is the launcher to come back to.
pub fn launch_args(s: &State, self_path: &str) -> Vec<String> {
    let Some(h) = s.hosts.get(s.sel) else { return Vec::new() };
    let (w, hgt) = (SIZE_W[s.size_ix], SIZE_H[s.size_ix]);
    let mut a: Vec<String> = ["sk-view", "--host", &h.addr, "--title", &format!("{} - sakusaku", h.name), "--size", SIZES[s.size_ix],
        "--window", &format!("1024x{}", 1024 * hgt / w), "--fps", FPS[s.fps_ix], "--kbps", RATES[s.rate_ix],
        "--decoder", if s.decoder_ix == 0 { "vaapi" } else { "software" }].iter().map(|x| x.to_string()).collect();
    if s.mode_ix == 1 { a.push("--fullscreen".to_string()); }
    if s.sound_ix == 1 { a.push("--no-audio".to_string()); }
    // Muting the host only makes sense while its sound comes here.
    if s.sound_ix == 0 && s.speakers_ix == 1 { a.push("--mute-host".to_string()); }
    a.extend(["--return".to_string(), self_path.to_string(), "--return-arg".to_string(), s.sel.to_string()]);
    a
}

/// Applies the command line: "--back N" reopens the app list of PC N. Returns Some(N) for "--launch N".
pub fn apply_args(s: &mut State, args: &[String]) -> Option<usize> {
    let mut launch = None;
    for i in 0..args.len() {
        let next = args.get(i + 1).map(|t| index_or(t, s.hosts.len().max(1), 0));
        if s.hosts.is_empty() { continue; }
        match (args[i].as_str(), next) {
            ("--back", Some(n)) => { s.sel = n; s.page = Page::Apps; }
            ("--launch", Some(n)) => { s.sel = n; s.page = Page::Apps; launch = Some(n); }
            _ => {}
        }
    }
    launch
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_hosts() -> State {
        let mut s = State::default();
        parse_conf("host=Mac (LAN)|192.168.0.16\nhost=10.0.0.9|10.0.0.9\nsize=2\nfps=9\n", &mut s);
        s
    }

    #[test]
    fn conf_round_trip_and_bad_values() {
        let s = two_hosts();
        assert_eq!(s.hosts.len(), 2);
        assert_eq!((s.size_ix, s.fps_ix), (2, 1), "an out-of-range value falls back to the default");
        let mut again = State::default();
        parse_conf(&render_conf(&s), &mut again);
        assert_eq!(again.hosts, s.hosts);
        assert_eq!((again.size_ix, again.fps_ix, again.rate_ix, again.mode_ix, again.decoder_ix, again.sound_ix), (2, 1, 1, 0, 0, 0));
        // The sound setting is saved like the others.
        assert_eq!(update(&mut again, Msg::SetSound(1)).len(), 1);
        let mut third = State::default();
        parse_conf(&render_conf(&again), &mut third);
        assert_eq!(third.sound_ix, 1);
    }

    #[test]
    fn status_survives_a_refresh_until_the_answers_arrive() {
        let mut s = two_hosts();
        assert_eq!(update(&mut s, Msg::Refresh), vec![Effect::Ask]);
        assert_eq!(s.status(0), Status::Offline, "never answered");
        update(&mut s, Msg::Answers(vec![Answer { slot: 0, busy: false, name: "mac".into() }]));
        assert_eq!((s.status(0), s.status(1)), (Status::Online, Status::Offline));
        update(&mut s, Msg::Refresh);
        assert_eq!(s.status(0), Status::Online, "no flicker while waiting");
        update(&mut s, Msg::Answers(vec![]));
        assert_eq!(s.status(0), Status::Offline, "no answer this round");
    }

    #[test]
    fn reported_name_replaces_only_an_address() {
        let mut s = two_hosts();
        update(&mut s, Msg::Refresh);
        let fx = update(&mut s, Msg::Answers(vec![
            Answer { slot: 0, busy: true, name: "studio-mac".into() },
            Answer { slot: 1, busy: false, name: "studio-mac".into() },
            Answer { slot: 7, busy: false, name: "ghost".into() },
        ]));
        assert_eq!(s.hosts[0].name, "Mac (LAN)");
        assert_eq!(s.hosts[1].name, "studio-mac");
        assert_eq!(s.status(0), Status::Streaming);
        assert_eq!(fx, vec![Effect::Save]);
    }

    #[test]
    fn add_and_remove() {
        let mut s = two_hosts();
        update(&mut s, Msg::ShowAdd);
        update(&mut s, Msg::AddText("  100.64.0.2 ".into()));
        assert_eq!(update(&mut s, Msg::ConfirmAdd), vec![Effect::Save, Effect::Ask]);
        assert_eq!(s.hosts[2].addr, "100.64.0.2");
        assert!(!s.adding);
        update(&mut s, Msg::ShowAdd);
        assert!(update(&mut s, Msg::ConfirmAdd).is_empty(), "an empty address adds nothing");
        update(&mut s, Msg::AskDelete(1));
        assert_eq!(update(&mut s, Msg::ConfirmDelete), vec![Effect::Save, Effect::Ask]);
        assert_eq!(s.hosts.iter().map(|h| h.addr.as_str()).collect::<Vec<_>>(), ["192.168.0.16", "100.64.0.2"]);
        assert_eq!((s.sel, s.page, s.deleting), (0, Page::Computers, false));
    }

    #[test]
    fn pages_and_settings() {
        let mut s = two_hosts();
        assert_eq!(update(&mut s, Msg::OpenHost(1)), vec![Effect::Ask]);
        assert_eq!((s.page, s.sel, s.title()), (Page::Apps, 1, "10.0.0.9".to_string()));
        assert!(update(&mut s, Msg::OpenHost(9)).is_empty());
        assert_eq!(update(&mut s, Msg::SetRate(3)), vec![Effect::Save]);
        assert!(update(&mut s, Msg::SetRate(3)).is_empty(), "unchanged value is not saved again");
        assert!(update(&mut s, Msg::SetRate(9)).is_empty());
        assert_eq!(update(&mut s, Msg::Launch), vec![Effect::Launch]);
        update(&mut s, Msg::LaunchFailed("no viewer".into()));
        assert_eq!(s.note, "no viewer");
    }

    #[test]
    fn viewer_arguments() {
        let mut s = two_hosts();
        s.mode_ix = 1;
        let a = launch_args(&s, "/bin/launcher");
        let joined = a.join(" ");
        assert!(joined.starts_with("sk-view --host 192.168.0.16 --title Mac (LAN) - sakusaku --size 1920x1248 --window 1024x665 --fps 60 --kbps 10000 --decoder vaapi --fullscreen"), "{joined}");
        assert!(joined.ends_with("--return /bin/launcher --return-arg 0"));
        // Sound is on unless switched off.
        assert!(!joined.contains("--no-audio"));
        s.sound_ix = 1;
        assert!(launch_args(&s, "/bin/launcher").join(" ").contains("--fullscreen --no-audio --return"));
        // The host is muted only while its sound comes here.
        s.speakers_ix = 1;
        assert!(!launch_args(&s, "/bin/launcher").join(" ").contains("--mute-host"));
        s.sound_ix = 0;
        assert!(launch_args(&s, "/bin/launcher").join(" ").contains("--fullscreen --mute-host --return"));
        let mut t = two_hosts();
        assert_eq!(apply_args(&mut t, &["x".into(), "--back".into(), "1".into()]), None);
        assert_eq!((t.page, t.sel), (Page::Apps, 1));
        assert_eq!(apply_args(&mut t, &["--launch".into(), "7".into()]), Some(0), "an unknown index falls back to the first PC");
    }
}
