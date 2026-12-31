#![windows_subsystem = "windows"]
use roxmltree::Node;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};
mod art;
#[cfg(windows)]
mod desktop;
mod updates;
#[cfg(windows)]
fn main() {
    unsafe { desktop::run() }
}
#[cfg(not(windows))]
fn main() {
    println!("Windows desktop required")
}
const ROLES: &str = include_str!("roles.tsv");
const BASE: &str = include_str!("palettes.txt");
type Rect = [i32; 4];
#[derive(Clone, Default, Serialize, Deserialize, Debug, PartialEq)]
struct Slot {
    path: String,
    title: String,
    #[serde(default)]
    discord_popup: bool,
    #[serde(default)]
    skip_startup: bool,
    class: String,
    screen: String,
    rect: Rect,
    max: bool,
    #[serde(default)]
    id: Option<(isize, u32, u64)>,
    #[serde(skip)]
    wait: bool,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
struct Theme {
    base: usize,
    colors: BTreeMap<usize, u32>,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            base: 1,
            colors: BTreeMap::new(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
struct Data {
    apps: Vec<Slot>,
    locked: bool,
    keys: [(u32, u32); 2],
    theme: Theme,
    saved: BTreeMap<String, Theme>,
    active: String,
}
impl Default for Data {
    fn default() -> Self {
        Self {
            apps: vec![],
            locked: false,
            keys: [(3, 76), (3, 83)],
            theme: Theme::default(),
            saved: BTreeMap::new(),
            active: String::new(),
        }
    }
}
fn keys() -> Vec<(u32, String)> {
    let mut v: Vec<_> = ('A'..='Z')
        .chain('0'..='9')
        .map(|c| (c as u32, c.to_string()))
        .collect();
    for i in 1..=24 {
        v.push((111 + i, format!("F{i}")))
    }
    for i in 0..10 {
        v.push((96 + i, format!("NumPad{i}")))
    }
    for (k, n) in [
        (45, "Insert"),
        (46, "Delete"),
        (36, "Home"),
        (35, "End"),
        (33, "PageUp"),
        (34, "PageDown"),
        (38, "Up"),
        (40, "Down"),
        (37, "Left"),
        (39, "Right"),
        (32, "Space"),
        (13, "Enter"),
        (9, "Tab"),
        (27, "Escape"),
        (8, "Back"),
        (107, "Add"),
        (109, "Subtract"),
        (106, "Multiply"),
        (111, "Divide"),
        (110, "Decimal"),
    ] {
        v.push((k, n.into()))
    }
    v
}
fn valid(k: [(u32, u32); 2]) -> bool {
    k[0] != k[1]
        && k.iter().all(|&(m, v)| {
            m < 16 && (m != 0 || (112..=135).contains(&v)) && keys().iter().any(|x| x.0 == v)
        })
}
fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0)
}
fn get(n: Node, k: &str) -> String {
    n.children()
        .find(|x| x.has_tag_name(k))
        .and_then(|x| x.text())
        .unwrap_or("")
        .into()
}
fn theme(n: Node) -> Theme {
    let mut t = Theme {
        base: get(n, "Preset").parse().unwrap_or(1),
        ..Default::default()
    };
    for a in n.descendants().filter(|x| x.has_tag_name("ColorOverride")) {
        if let Some(i) = ROLES
            .lines()
            .position(|r| r.split('\t').nth(1) == Some(&get(a, "Role")))
        {
            t.colors.insert(i, hex(&get(a, "Hex")));
        }
    }
    t
}
fn load(dir: &Path) -> Result<Data, String> {
    let mut d = Data::default();
    let file = dir.join("rust-v06.json");
    if file.exists() {
        return serde_json::from_slice(&fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string());
    }
    for name in ["layout.xml", "themes.xml", "theme.v3.xml"] {
        let f = dir.join(name);
        if !f.exists() {
            continue;
        }
        let raw = fs::read_to_string(f).map_err(|e| e.to_string())?;
        let doc = roxmltree::Document::parse(&raw).map_err(|e| e.to_string())?;
        let n = doc.root_element();
        if name == "layout.xml" {
            for x in n.descendants().filter(|x| x.has_tag_name("Slot")) {
                d.apps.push(Slot {
                    path: get(x, "Path"),
                    id: legacy_id(x),
                    title: get(x, "Title"),
                    class: get(x, "WindowClass"),
                    screen: get(x, "Screen"),
                    rect: ["X", "Y", "W", "H"].map(|a| get(x, a).parse().unwrap_or(0)),
                    max: get(x, "Max") == "true",
                    ..Default::default()
                });
            }
            d.locked = get(n, "Locked") == "true" && !d.apps.is_empty();
            for (i, p) in ["Lock", "Save"].iter().enumerate() {
                let v = get(n, &format!("{p}Key"));
                if let Some((code, _)) = keys().iter().find(|x| x.1 == v) {
                    d.keys[i] = (get(n, &format!("{p}Mods")).parse().unwrap_or(3), *code);
                }
            }
            if !valid(d.keys) {
                d.keys = Data::default().keys
            }
        } else {
            if name == "themes.xml" {
                d.active = get(n, "Active");
                if let Some(x) = n.children().find(|x| x.has_tag_name("Current")) {
                    d.theme = theme(x)
                }
                for a in n.descendants().filter(|x| x.has_tag_name("NamedTheme")) {
                    let profile = a.children().find(|x| x.has_tag_name("Colors")).unwrap_or(a);
                    d.saved.insert(get(a, "Name"), theme(profile));
                }
            } else {
                d.theme = theme(n)
            }
            break;
        }
    }
    Ok(d)
}
fn save(dir: &Path, d: &Data) -> std::io::Result<()> {
    let f = dir.join("rust-v06.json");
    let tmp = dir.join("rust-v06.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(d)?)?;
    if f.exists() {
        fs::copy(&f, dir.join("rust-v06.bak"))?;
    }
    fs::rename(tmp, f)
}
fn mix(a: u32, b: u32, t: f64) -> u32 {
    [0, 8, 16]
        .into_iter()
        .map(|i| {
            ((((a >> i) & 255u32) as f64 * (1. - t) + ((b >> i) & 255u32) as f64 * t) as u32) << i
        })
        .sum()
}
fn colors(t: &Theme) -> [u32; 56] {
    let mut p = [0; 56];
    for (i, r) in ROLES.lines().enumerate() {
        p[i] = hex(r.split('\t').last().unwrap())
    }
    for (i, v) in [0, 1, 2, 4, 5, 6, 7, 8, 9].into_iter().zip(
        BASE.lines()
            .nth(t.base)
            .unwrap_or_else(|| BASE.lines().nth(1).unwrap())
            .split('|')
            .skip(1),
    ) {
        p[i] = *t.colors.get(&i).unwrap_or(&hex(v))
    }
    let [bg, _, s, _, r, l, f, m, a, b, ..] = p;
    let ink = if ((a >> 16) * 299 + ((a >> 8) & 255) * 587 + (a & 255) * 114) > 140000 {
        0xb1612
    } else {
        0xffffff
    };
    p[3] = mix(s, r, 0.36);
    p[10..51].copy_from_slice(&[
        a,
        mix(a, b, 0.26),
        ink,
        mix(a, f, 0.15),
        r,
        mix(r, s, 0.25),
        f,
        l,
        s,
        a,
        bg,
        mix(r, s, 0.7),
        m,
        mix(f, 0xcd5c5c, 0.45),
        b,
        s,
        r,
        mix(r, a, 0.12),
        l,
        a,
        s,
        f,
        r,
        f,
        a,
        a,
        m,
        a,
        ink,
        l,
        f,
        mix(bg, r, 0.58),
        bg,
        l,
        a,
        mix(s, bg, 0.25),
        f,
        m,
        f,
        r,
        bg,
    ]);
    p[51] = a;
    p[52] = b;
    for (&i, &v) in &t.colors {
        if i < 56 {
            p[i] = v
        }
    }
    p
}
fn hsv(h: f64, s: f64, v: u32) -> u32 {
    let h = h.rem_euclid(6.);
    let c = v as f64 * s.min(1.);
    let m = v as f64 - c;
    let x = (m + c * (1. - (h % 2. - 1.).abs())).round() as u32;
    let m = m.round() as u32;
    let [r, g, b] = [
        [v, x, m],
        [x, v, m],
        [m, v, x],
        [m, x, v],
        [x, m, v],
        [v, m, x],
    ][h as usize % 6];
    r << 16 | g << 8 | b
}
fn unpack(c: u32) -> (f64, f64, u32) {
    let [r, g, b] = [c >> 16, (c >> 8) & 255, c & 255].map(|x| x as f64);
    let v = r.max(g).max(b);
    let d = v - r.min(g).min(b);
    if d == 0. {
        return (0., 0., v as u32);
    }
    (
        if v == r {
            (g - b) / d
        } else if v == g {
            2. + (b - r) / d
        } else {
            4. + (r - g) / d
        },
        d / v,
        v as u32,
    )
}
fn resolve(slot: &mut Slot, all: &[Slot]) -> Option<usize> {
    if is_discord(&slot.path) {
        return resolve_discord(slot, all);
    }
    let candidates: Vec<_> = all
        .iter()
        .enumerate()
        .filter(|(_, a)| a.path.eq_ignore_ascii_case(&slot.path))
        .collect();
    if let Some(id) = slot.id {
        if let Some((i, _)) = candidates.iter().find(|(_, a)| a.id == Some(id)) {
            return Some(*i);
        }
        slot.id = None;
        slot.wait = true;
    }
    if slot.wait {
        slot.wait = !candidates.is_empty();
        return None;
    }
    let mut ok: Vec<_> = candidates
        .into_iter()
        .filter(|(_, a)| {
            let name = a.title.to_lowercase();
            (slot.class.is_empty() || a.class == slot.class)
                && ![
                    "picture-in-picture",
                    "picture in picture",
                    "discord popout",
                    "discord pop-out",
                    "discord stream pop",
                ]
                .iter()
                .any(|s| name.starts_with(s))
        })
        .collect();
    if ok.len() > 1 {
        ok.retain(|(_, a)| a.title == slot.title)
    }
    if ok.len() != 1 {
        return None;
    }
    slot.id = ok[0].1.id;
    Some(ok[0].0)
}

fn legacy_id(n: Node) -> Option<(isize, u32, u64)> {
    let ticks = get(n, "LastStartTicks")
        .parse::<u64>()
        .ok()?
        .checked_sub(504911232000000000)?;
    Some((
        get(n, "LastWindowId").parse().ok()?,
        get(n, "LastPid").parse().ok()?,
        ticks,
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn window(h: isize, title: &str) -> Slot {
        Slot {
            path: "browser.exe".into(),
            title: title.into(),
            id: Some((h, 1, 99)),
            ..Default::default()
        }
    }
    #[test]
    fn extra_windows() {
        let mut s = window(1, "main");
        let other = window(2, "other");
        assert_eq!(
            resolve(&mut s, &[other.clone(), window(1, "changed title")]),
            Some(1)
        );
        assert_eq!(resolve(&mut s, &[other.clone()]), None);
        assert_eq!(resolve(&mut s, &[other]), None);
        assert_eq!(resolve(&mut s, &[]), None);
        assert_eq!(resolve(&mut s, &[window(4, "new")]), Some(0));
    }
    #[test]
    fn ambiguous() {
        let mut s = window(1, "main");
        s.id = None;
        assert_eq!(
            resolve(&mut s, &[window(2, "other"), window(3, "other")]),
            None
        );
        assert_eq!(
            resolve(
                &mut s,
                &[
                    window(2, "Discord pop-out"),
                    window(3, "Picture-in-Picture")
                ]
            ),
            None
        );
        assert_eq!(
            resolve(&mut s, &[window(2, "other"), window(3, "main")]),
            Some(1)
        );
    }
    #[test]
    fn shortcuts() {
        assert!(valid(Data::default().keys));
        assert!(valid([(0, 112), (8, 77)]));
        assert!(!valid([(3, 76); 2]));
        assert!(!valid([(0, 75), (3, 76)]));
    }
    #[test]
    fn palettes() {
        assert_eq!(BASE.lines().count(), 50);
        assert_eq!(ROLES.lines().count(), 56);
        for base in 0..50 {
            let mut t = Theme {
                base,
                ..Default::default()
            };
            for c in colors(&t) {
                let (h, s, v) = unpack(c);
                assert_eq!(hsv(h, s, v), c);
            }
            for i in 0..56 {
                t.colors.insert(i, 0x123456);
                assert_eq!(colors(&t)[i], 0x123456);
            }
        }
    }
    #[test]
    fn migrate() {
        let dir = std::env::temp_dir().join(format!("gator-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("layout.xml"),"<Layout><Apps><Slot><Path>test.exe</Path><LastWindowId>7</LastWindowId><LastPid>8</LastPid><LastStartTicks>504911232000000009</LastStartTicks><X>-10</X><Y>2</Y><W>500</W><H>300</H><Max>true</Max></Slot></Apps><Locked>true</Locked><LockKey>K</LockKey><LockMods>5</LockMods></Layout>").unwrap();
        fs::write(dir.join("themes.xml"),"<ThemeLibrary><Saved><NamedTheme><Name>Gaming</Name><Colors><Preset>8</Preset><Overrides><ColorOverride><Role>Accent</Role><Hex>#ffaa33</Hex></ColorOverride></Overrides></Colors></NamedTheme></Saved><Current><Preset>2</Preset></Current><Active>Gaming</Active></ThemeLibrary>").unwrap();
        let mut d = load(&dir).unwrap();
        assert!(d.locked && d.apps[0].max);
        assert_eq!(d.apps[0].rect, [-10, 2, 500, 300]);
        assert_eq!(d.apps[0].id, Some((7, 8, 9)));
        assert_eq!(d.keys[0], (5, 75));
        assert_eq!(d.theme.base, 2);
        assert_eq!(d.saved["Gaming"].base, 8);
        assert_eq!(colors(&d.saved["Gaming"])[8], 0xffaa33);
        save(&dir, &d).unwrap();
        assert_eq!(load(&dir).unwrap(), d);
        d.saved.clear();
        d.active.clear();
        save(&dir, &d).unwrap();
        assert_eq!(load(&dir).unwrap(), d);
        assert!(dir.join("rust-v06.bak").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}

// Group the original theme keys without changing the saved profile format.
struct ColourGroup {
    label: &'static str,
    help: &'static str,
    roles: &'static [usize],
}
const GROUPS: [ColourGroup; 6] = [
    ColourGroup {
        label: "Background",
        help: "Behind the dashboard and settings",
        roles: &[0, 1, 20, 42, 50],
    },
    ColourGroup {
        label: "Panels",
        help: "Cards, lists and drop-down menus",
        roles: &[2, 3, 4, 18, 21, 25, 26, 30, 32, 41, 45, 49],
    },
    ColourGroup {
        label: "Text",
        help: "Headings, labels and descriptions",
        roles: &[6, 7, 16, 22, 23, 31, 33, 36, 40, 46, 47, 48],
    },
    ColourGroup {
        label: "Borders",
        help: "Lines around panels, rows and screens",
        roles: &[5, 17, 28, 39, 43],
    },
    ColourGroup {
        label: "Buttons",
        help: "Buttons and the active tab",
        roles: &[10, 11, 12, 13, 14, 15],
    },
    ColourGroup {
        label: "Highlights",
        help: "Selections, check marks and lock status",
        roles: &[35, 8, 9, 19, 24, 27, 29, 34, 37, 38, 44, 51, 52, 53, 54, 55],
    },
];
impl Theme {
    fn change_group(&mut self, index: usize, value: Option<u32>) {
        let roles = GROUPS[index].roles;
        for r in roles {
            self.colors.remove(r);
        }
        if let Some(c) = value {
            self.colors.insert(roles[0], c);
            match index {
                0 => {
                    self.colors.insert(1, mix(c, 0xffffff, 0.055));
                }
                1 => {
                    self.colors.insert(4, mix(c, 0xffffff, 0.06));
                }
                2 => {
                    self.colors.insert(7, mix(c, colors(self)[2], 0.28));
                }
                4 => {
                    self.colors.insert(11, mix(c, 0, 0.07));
                    self.colors.insert(
                        12,
                        if (c >> 16) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114 > 140000 {
                            0x071623
                        } else {
                            0xffffff
                        },
                    );
                    self.colors.insert(13, mix(c, 0xffffff, 0.16));
                    let panel = colors(self)[2];
                    self.colors.insert(14, mix(panel, c, 0.22));
                    self.colors.insert(15, mix(panel, c, 0.13));
                }
                5 => {
                    for key in [19, 24, 29, 34, 37, 44, 51] {
                        self.colors.insert(key, c);
                    }
                    self.colors.insert(27, mix(colors(self)[4], c, 0.15));
                    self.colors.insert(
                        38,
                        if (c >> 16) * 299 + ((c >> 8) & 255) * 587 + (c & 255) * 114 > 140000 {
                            0x071623
                        } else {
                            0xffffff
                        },
                    );
                }
                _ => {}
            }
        }
    }
}
#[test]
fn simplified_theme() {
    let mut t = Theme::default();
    let original = colors(&t);
    let mut all = vec![];
    for (i, g) in GROUPS.iter().enumerate() {
        assert!(!g.label.is_empty() && !g.help.is_empty());
        all.extend_from_slice(g.roles);
        t.change_group(i, Some(0x334455 + i as u32));
    }
    all.sort();
    assert_eq!(all, (0..56).collect::<Vec<_>>());
    for (i, g) in GROUPS.iter().enumerate() {
        assert_eq!(colors(&t)[g.roles[0]], 0x334455 + i as u32);
        t.change_group(i, None);
    }
    assert_eq!(colors(&t), original);
}
#[test]
fn highlights_preserve_button_colour() {
    let mut t = Theme::default();
    let p = colors(&t);
    t.change_group(5, Some(0xff1234));
    assert_eq!(colors(&t)[10..14], p[10..14]);
    assert_eq!(colors(&t)[29], 0xff1234);
}

fn is_discord(path: &str) -> bool {
    let exe = path.rsplit(['/', '\\']).next().unwrap_or("");
    ["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"]
        .iter()
        .any(|s| exe.eq_ignore_ascii_case(s))
}
fn is_popup_title(title: &str) -> bool {
    let name = title.trim().to_lowercase();
    !(name == "discord" || name.ends_with(" - discord") || name.ends_with(" — discord"))
}
fn same_position(a: &Slot, b: &Slot) -> bool {
    a.path.eq_ignore_ascii_case(&b.path)
        && (!is_discord(&a.path)
            || (a.discord_popup == b.discord_popup
                && (!a.discord_popup || a.title.trim() == b.title.trim())))
}
// A closed stream may reopen with a different handle while Discord stays running.
fn resolve_discord(slot: &mut Slot, all: &[Slot]) -> Option<usize> {
    slot.wait = false;
    let mut matches = all.iter().enumerate().filter(|(_, x)| {
        same_position(slot, x) && (slot.class.is_empty() || x.class == slot.class)
    });
    let mut first = None;
    let mut count = 0;
    for (idx, x) in &mut matches {
        if slot.id.is_some() && slot.id == x.id {
            return Some(idx);
        }
        first = Some(idx);
        count += 1;
    }
    slot.id = None;
    if count != 1 {
        return None;
    }
    let i = first?;
    slot.id = all[i].id;
    Some(i)
}
#[cfg(test)]
mod discord_tests {
    use super::*;
    fn win(id: isize, title: &str) -> Slot {
        Slot {
            path: r"C:\app\Discord.exe".into(),
            title: title.to_owned(),
            id: Some((id, 20, 30)),
            discord_popup: is_popup_title(title),
            ..Default::default()
        }
    }
    #[test]
    fn separate_streams_and_camera() {
        let main = win(1, "Nerding Out | LSG Lounge - Discord");
        let a = win(2, "synrgg's Stream");
        let b = win(3, "laf2229's Stream");
        let cam = win(4, "synrgg's Camera");
        let mut saved = vec![main.clone()];
        for item in [a.clone(), b.clone(), cam.clone()] {
            assert!(!saved.iter().any(|s| same_position(s, &item)));
            saved.push(item);
        }
        let live = [cam, b, win(1, "Friends - Discord"), a];
        for (i, slot) in saved.iter_mut().enumerate() {
            assert_eq!(resolve(slot, &live), Some([2, 3, 1, 0][i]))
        }
    }
    #[test]
    fn no_takeover() {
        let mut main = win(1, "Discord");
        let mut stream = win(2, "A's Stream");
        assert_eq!(resolve(&mut main, &[win(1, "B's Stream")]), None);
        assert_eq!(
            resolve(&mut stream, &[win(2, "B's Stream"), win(1, "Discord")]),
            None
        );
        assert_eq!(
            resolve(&mut stream, &[win(3, "A's Stream"), win(1, "Discord")]),
            Some(0)
        );
        assert_eq!(resolve(&mut main, &[win(4, "Chat - Discord")]), Some(0));
    }
    #[test]
    fn ambiguous_popups_are_skipped() {
        let mut a = win(1, "Camera");
        assert_eq!(resolve(&mut a, &[win(2, "Camera"), win(3, "Camera")]), None);
        assert_eq!(resolve(&mut a, &[win(3, "Camera")]), Some(0));
    }
    #[test]
    fn old_layout_and_saved_positions() {
        let mut a = win(1, "Home - Discord");
        a.rect = [10, 20, 500, 600];
        let mut old = serde_json::to_value(&a).unwrap();
        old.as_object_mut().unwrap().remove("discord_popup");
        let old: Slot = serde_json::from_value(old).unwrap();
        assert_eq!(old, a);
        let mut stream = win(2, "A's Stream");
        stream.rect = [80, 100, 900, 500];
        let saved = vec![old, stream];
        let mut copy: Vec<Slot> =
            serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(copy, saved);
        assert_eq!(resolve(&mut copy[1], &[win(6, "A's Stream")]), Some(0));
        assert_eq!(copy[0], a);
    }
}

#[derive(Clone, Copy)]
struct Gallery {
    offset: usize,
    index: usize,
    chosen: bool,
}
impl Gallery {
    fn open(theme: &Theme) -> Self {
        Self::group(theme, false)
    }
    fn group(theme: &Theme, premium: bool) -> Self {
        let offset = if premium { 25 } else { 0 };
        Self {
            offset,
            index: theme
                .base
                .checked_sub(offset)
                .filter(|i| *i < 25)
                .unwrap_or(0),
            chosen: false,
        }
    }
    fn select(&mut self, i: usize) {
        if i < 25 {
            self.index = i;
            self.chosen = true
        }
    }
    fn step(&mut self, delta: isize) {
        self.select(self.index.saturating_add_signed(delta).min(24))
    }
    fn preview(&self, original: &Theme) -> Theme {
        if self.chosen {
            Theme {
                base: self.offset + self.index,
                ..Default::default()
            }
        } else {
            original.clone()
        }
    }
    fn tile(i: usize) -> Rect {
        [
            48 + 215 * (i % 5) as i32,
            201 + 78 * (i / 5) as i32,
            204,
            69,
        ]
    }
}
#[test]
fn gallery_preview_is_reversible() {
    let mut d = Data::default();
    d.theme.change_group(4, Some(0x12ab34));
    d.active = "My colours".into();
    d.saved.insert(d.active.clone(), d.theme.clone());
    let old = d.clone();
    let mut g = Gallery::open(&d.theme);
    assert_eq!(g.preview(&d.theme), d.theme);
    g.select(7);
    assert_eq!(g.preview(&d.theme).base, 7);
    assert_eq!(old, d);
    d.theme = g.preview(&d.theme);
    assert!(d.theme.colors.is_empty());
    assert_eq!(old.saved, d.saved);
}
#[test]
fn gallery_navigation_and_bounds() {
    let mut g = Gallery::open(&Theme::default());
    g.step(-5);
    assert_eq!(g.index, 0);
    g.step(5);
    assert_eq!(g.index, 5);
    g.step(30);
    assert_eq!(g.index, 24);
    for i in 0..25 {
        let [x, y, w, h] = Gallery::tile(i);
        assert!(x >= 40 && x + w < 1125 && y >= 200 && y + h < 590);
        g.select(i);
        assert_eq!(g.index, i);
    }
}

impl Slot {
    fn startup_selected(&self) -> bool {
        !self.discord_popup && !self.skip_startup
    }
    fn should_launch(&self, sign_in: bool, master: bool, open: &[Slot]) -> bool {
        !self.discord_popup
            && (!sign_in || (master && self.startup_selected()))
            && !open.iter().any(|a| a.path.eq_ignore_ascii_case(&self.path))
    }
    fn update_geometry(&mut self, live: &Slot) {
        let skip = self.skip_startup;
        *self = live.clone();
        self.skip_startup = skip;
    }
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    #[test]
    fn master_pauses_selections() {
        let mut a = Slot::default();
        assert!(a.should_launch(true, true, &[]));
        assert!(!a.should_launch(true, false, &[]));
        a.skip_startup = true;
        assert!(!a.should_launch(true, true, &[]));
        assert!(!a.should_launch(true, false, &[]));
        assert!(a.should_launch(false, false, &[]));
    }
    #[test]
    fn selections_survive_capture_and_restart() {
        let mut a = Slot {
            skip_startup: true,
            ..Default::default()
        };
        a.update_geometry(&Slot {
            rect: [0, 0, 800, 600],
            ..Default::default()
        });
        let b: Slot = serde_json::from_slice(&serde_json::to_vec(&a).unwrap()).unwrap();
        assert_eq!(b.rect, [0, 0, 800, 600]);
        assert!(!b.startup_selected());
        let mut legacy = serde_json::to_value(b).unwrap();
        legacy.as_object_mut().unwrap().remove("skip_startup");
        assert!(serde_json::from_value::<Slot>(legacy)
            .unwrap()
            .startup_selected());
    }
    #[test]
    fn no_duplicate_or_popout_launch() {
        let a = Slot {
            path: "Discord.exe".into(),
            ..Default::default()
        };
        assert!(!a.should_launch(true, true, &[a.clone()]));
        let pop = Slot {
            discord_popup: true,
            ..a
        };
        assert!(!pop.should_launch(true, true, &[]));
        assert!(!pop.should_launch(false, true, &[]));
    }
}

#[test]
fn premium_roundtrip() {
    let old = Theme::default();
    let mut g = Gallery::group(&old, true);
    assert_eq!(g.preview(&old), old);
    for i in 0..25 {
        g.select(i);
        let t = g.preview(&old);
        assert_eq!(t.base, 25 + i);
        let copy: Theme = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
        assert_eq!(Gallery::group(&copy, true).index, i);
        assert_eq!(copy, t);
    }
    g.step(1);
    assert_eq!(g.index, 24);
    g.step(-100);
    assert_eq!(g.index, 0);
}

fn restore_rect([x, y, w, h]: Rect, maximized: bool, screen: Option<(Rect, Rect)>) -> Option<Rect> {
    let ([l, t, r, b], [al, at, ar, ab]) = screen?;
    let [x, y, w, h] = if maximized {
        [al + 40, at + 40, ar - al - 80, ab - at - 80]
    } else {
        [l.saturating_add(x), t.saturating_add(y), w, h]
    };
    (w > 0 && h > 0 && x < r && y < b && x.saturating_add(w) > l && y.saturating_add(h) > t)
        .then_some([x, y, w, h])
}
#[test]
fn monitor_disconnect_and_reconnect() {
    let saved = [10, 20, 750, 950];
    assert_eq!(restore_rect(saved, false, None), None);
    for (x, y, w, h) in [
        (-1080, -200, 1080, 1920),
        (0, 0, 2560, 1440),
        (2560, 0, 1920, 1080),
    ] {
        let screen = Some(([x, y, x + w, y + h], [x, y, x + w, y + h - 50]));
        assert_eq!(
            restore_rect(saved, false, screen),
            Some([x + 10, y + 20, 750, 950])
        );
        assert_eq!(
            restore_rect(saved, true, screen),
            Some([x + 40, y + 40, w - 80, h - 130])
        );
        assert_eq!(restore_rect([w, 0, 10, 10], false, screen), None);
    }
}
