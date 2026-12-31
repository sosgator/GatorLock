use super::*;
use std::{
    cell::RefCell,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{LibraryLoader::*, Threading::*},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn string(buf: &[u16]) -> String {
    String::from_utf16_lossy(buf.split(|&v| v == 0).next().unwrap())
}
fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
unsafe fn msg(h: HWND, s: &str, flags: u32) -> i32 {
    MessageBoxW(h, w(s).as_ptr(), w("Gator Lock").as_ptr(), flags)
}
unsafe fn info(m: HMONITOR) -> (String, RECT, RECT, bool) {
    let mut i: MONITORINFOEXW = std::mem::zeroed();
    i.monitorInfo.cbSize = std::mem::size_of_val(&i) as _;
    GetMonitorInfoW(m, &mut i.monitorInfo);
    (
        string(&i.szDevice),
        i.monitorInfo.rcMonitor,
        i.monitorInfo.rcWork,
        i.monitorInfo.dwFlags & 1 != 0,
    )
}
unsafe extern "system" fn monitor(m: HMONITOR, _: HDC, _: *mut RECT, l: isize) -> i32 {
    (*(l as *mut Vec<HMONITOR>)).push(m);
    1
}
unsafe fn screens() -> Vec<HMONITOR> {
    let mut out = vec![];
    EnumDisplayMonitors(0, null(), Some(monitor), &mut out as *mut _ as _);
    out
}
unsafe fn identity(h: HWND) -> Option<(isize, u32, u64, String)> {
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == GetCurrentProcessId() {
        return None;
    }
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if p == 0 {
        return None;
    }
    let mut path = [0; 4096];
    let mut len = 4096;
    let mut times: [FILETIME; 4] = std::mem::zeroed();
    let t = times.as_mut_ptr();
    let good = QueryFullProcessImageNameW(p, 0, path.as_mut_ptr(), &mut len) != 0
        && GetProcessTimes(p, t, t.add(1), t.add(2), t.add(3)) != 0;
    CloseHandle(p);
    if !good {
        return None;
    }
    Some((
        h,
        pid,
        (times[0].dwHighDateTime as u64) << 32 | times[0].dwLowDateTime as u64,
        string(&path),
    ))
}
unsafe fn capture(h: HWND) -> Option<Slot> {
    if IsWindowVisible(h) == 0 {
        return None;
    }
    let mut cloak = 0u32;
    DwmGetWindowAttribute(h, DWMWA_CLOAKED as _, &mut cloak as *mut _ as _, 4);
    if cloak != 0 {
        return None;
    }
    let mut buf = [0; 1024];
    if GetWindowTextW(h, buf.as_mut_ptr(), 1024) == 0 {
        return None;
    }
    let title = string(&buf);
    let (_, pid, time, path) = identity(h)?;
    let auxiliary = GetWindow(h, GW_OWNER) != 0
        || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
    let discord_popup = is_discord(&path) && (auxiliary || is_popup_title(&title));
    if auxiliary && !discord_popup {
        return None;
    }
    if matches!(
        app(&path).to_lowercase().as_str(),
        "explorer"
            | "applicationframehost"
            | "shellexperiencehost"
            | "startmenuexperiencehost"
            | "systemsettings"
    ) {
        return None;
    }
    let mut r: RECT = std::mem::zeroed();
    if GetWindowRect(h, &mut r) == 0 {
        return None;
    }
    let (screen, b, _, _) = info(MonitorFromWindow(h, 2));
    buf.fill(0);
    GetClassNameW(h, buf.as_mut_ptr(), 1024);
    Some(Slot {
        skip_startup: true,
        discord_popup,
        path,
        title,
        class: string(&buf),
        screen,
        rect: [
            r.left - b.left,
            r.top - b.top,
            r.right - r.left,
            r.bottom - r.top,
        ],
        max: IsZoomed(h) != 0,
        id: Some((h, pid, time)),
        wait: false,
    })
}
fn app(path: &str) -> &str {
    Path::new(path)
        .file_stem()
        .and_then(|x| x.to_str())
        .unwrap_or(path)
}
unsafe extern "system" fn enumerate(h: HWND, l: isize) -> i32 {
    if let Some(a) = capture(h) {
        (*(l as *mut Vec<Slot>)).push(a)
    }
    1
}
unsafe fn windows() -> Vec<Slot> {
    let mut v: Vec<Slot> = vec![];
    EnumWindows(Some(enumerate), &mut v as *mut _ as _);
    v.sort_by_key(|a| a.path.clone());
    v
}
unsafe fn sync(d: &mut Data, mode: u8) -> usize {
    let all = windows();
    let monitors = screens();
    let mut count = 0;
    for a in &mut d.apps {
        if let Some((h, p, t)) = a.id {
            if !all.iter().any(|x| x.id == a.id)
                && identity(h).is_some_and(|(_, pid, time, _)| p == pid && t == time)
            {
                continue;
            }
        }
        let Some(i) = resolve(a, &all) else { continue };
        let win = &all[i];
        let h = win.id.unwrap().0;
        if IsIconic(h) != 0 {
            continue;
        }
        count += 1;
        if mode == 0 {
            continue;
        }
        if mode == 1 {
            a.update_geometry(win);
            continue;
        }
        let Some((_, b, area, _)) = monitors.iter().map(|m| info(*m)).find(|m| m.0 == a.screen)
        else {
            continue;
        };
        if win.max {
            if !a.max || win.screen != a.screen {
                ShowWindowAsync(h, 9);
            }
            continue;
        }
        let Some([x, y, width, height]) = restore_rect(
            a.rect,
            a.max,
            Some((
                [b.left, b.top, b.right, b.bottom],
                [area.left, area.top, area.right, area.bottom],
            )),
        ) else {
            continue;
        };
        if a.max || a.rect != win.rect || win.screen != a.screen {
            SetWindowPos(h, 0, x, y, width, height, 0x4014);
        }
        if a.max && MonitorFromWindow(h, 2) == MonitorFromPoint(POINT { x, y }, 2) {
            ShowWindowAsync(h, 3);
        }
    }
    count
}
unsafe fn bind(h: HWND, k: [(u32, u32); 2]) -> bool {
    UnregisterHotKey(h, 1);
    UnregisterHotKey(h, 2);
    let a = RegisterHotKey(h, 1, k[0].0 | 0x4000, k[0].1);
    let b = RegisterHotKey(h, 2, k[1].0 | 0x4000, k[1].1);
    a != 0 && b != 0
}
fn startup(arg: Option<bool>) -> bool {
    let mut c = Command::new("reg.exe");
    c.creation_flags(0x08000000);
    c.args([
        match arg {
            None => "query",
            Some(true) => "add",
            Some(false) => "delete",
        },
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
        "/v",
        "GatorLock",
    ]);
    if let Some(on) = arg {
        if on {
            c.args([
                "/d",
                &format!("\"{}\" /start", std::env::current_exe().unwrap().display()),
            ]);
        }
        c.arg("/f");
    }
    c.output().is_ok_and(|r| r.status.success())
}
unsafe fn tray(h: HWND, op: u32, locked: bool) {
    let mut n: NOTIFYICONDATAW = std::mem::zeroed();
    n.cbSize = std::mem::size_of_val(&n) as _;
    n.hWnd = h;
    n.uID = 1;
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = WM_APP + 1;
    n.hIcon = logo_icon(GetSystemMetrics(SM_CXSMICON));
    let tip = w(if locked {
        "Gator Lock | Locked"
    } else {
        "Gator Lock | Unlocked"
    });
    n.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(op, &n);
}
unsafe fn menu(h: HWND, items: Vec<String>) -> Option<usize> {
    let m = CreatePopupMenu();
    for (i, s) in items.iter().enumerate() {
        AppendMenuW(m, MF_STRING, i + 1, w(&s.replace('&', "&&")).as_ptr());
    }
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(h);
    let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, null());
    DestroyMenu(m);
    PostMessageW(h, WM_NULL, 0, 0);
    (r as usize).checked_sub(1)
}
fn shortcut((m, k): (u32, u32)) -> String {
    let mut a = vec![];
    for (i, s) in [(2, "Ctrl"), (1, "Alt"), (4, "Shift"), (8, "Win")] {
        if m & i != 0 {
            a.push(s.to_string())
        }
    }
    if let Some((_, s)) = keys().into_iter().find(|x| x.0 == k) {
        a.push(s)
    }
    a.join(" + ")
}
struct Ui {
    h: HWND,
    d: Data,
    dir: PathBuf,
    page: usize,
    settings: usize,
    selected: usize,
    scroll: usize,
    open: Vec<Slot>,
    index: usize,
    keys: [(u32, u32); 2],
    start: bool,
    retry: Instant,
    note: String,
    updater: updates::Updater,
    hit: Vec<(Rect, usize)>,
    gallery: Option<Gallery>,
    picker: Option<(usize, f64, f64, u32)>,
    name: Option<String>,
    hover: usize,
    drag: usize,
}
thread_local! {static UI:RefCell<Option<Ui>>=const{RefCell::new(None)};}
unsafe fn fill(dc: HDC, [x, y, b, h]: Rect, c: u32) {
    if b <= 0 || h <= 0 {
        return;
    }
    let brush = GetStockObject(DC_BRUSH as _) as _;
    SetDCBrushColor(dc, rgb(c));
    FillRect(
        dc,
        &RECT {
            left: x,
            top: y,
            right: x + b,
            bottom: y + h,
        },
        brush,
    );
}
unsafe fn frame(dc: HDC, [x, y, b, h]: Rect, c: u32) {
    for r in [
        [x, y, b, 1],
        [x, y, 1, h],
        [x + b - 1, y, 1, h],
        [x, y + h - 1, b, 1],
    ] {
        fill(dc, r, c)
    }
}
unsafe fn grad(dc: HDC, [x, y, b, h]: Rect, a: u32, z: u32) {
    for i in 0..h {
        fill(dc, [x, y + i, b, 1], mix(a, z, i as f64 / h as f64))
    }
}
unsafe fn text(dc: HDC, [x, y, b, h]: Rect, s: &str, col: u32, size: i32, center: bool) {
    let font = CreateFontW(
        -size,
        0,
        0,
        0,
        if size >= 16 { 650 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w("Segoe UI").as_ptr(),
    );
    let old = SelectObject(dc, font);
    SetBkMode(dc, 1);
    SetTextColor(dc, rgb(col));
    DrawTextW(
        dc,
        w(s).as_ptr(),
        -1,
        &mut RECT {
            left: x,
            top: y,
            right: x + b,
            bottom: y + h,
        },
        DT_SINGLELINE
            | DT_VCENTER
            | DT_END_ELLIPSIS
            | DT_NOPREFIX
            | if center { DT_CENTER } else { 0 },
    );
    SelectObject(dc, old);
    DeleteObject(font);
}
fn inside([a, b, w, h]: Rect, x: i32, y: i32) -> bool {
    x >= a && y >= b && x < a + w && y < b + h
}
unsafe fn monitors(dc: HDC, p: &[u32; 56], data: &Data, sel: usize) {
    let ms: Vec<_> = screens().iter().map(|m| info(*m)).collect();
    if ms.is_empty() {
        return;
    }
    let left = ms.iter().map(|x| x.1.left).min().unwrap();
    let top = ms.iter().map(|x| x.1.top).min().unwrap();
    let width = ms.iter().map(|x| x.1.right).max().unwrap() - left;
    let height = ms.iter().map(|x| x.1.bottom).max().unwrap() - top;
    let f = (838. / width as f64).min(212. / height as f64);
    let fit = |v: i32| (v as f64 * f) as i32;
    for (i, (name, b, _, primary)) in ms.iter().enumerate() {
        let x = 700 - fit(width) / 2 + fit(b.left - left) + 3;
        let y = 239 - fit(height) / 2 + fit(b.top - top) + 3;
        let bw = fit(b.right - b.left) - 6;
        let bh = fit(b.bottom - b.top) - 6;
        if bw < 10 || bh < 10 {
            continue;
        }
        let r = [x, y, bw, bh];
        grad(dc, r, p[41], p[42]);
        frame(dc, r, p[if *primary { 44 } else { 43 }]);
        let state = SaveDC(dc);
        IntersectClipRect(dc, x + 3, y + 3, x + bw - 3, y + bh - 3);
        for (j, a) in data
            .apps
            .iter()
            .enumerate()
            .filter(|(_, a)| a.screen == *name)
        {
            let [dx, dy, rw, rh] = a.rect;
            let c = p[51 + j % 5];
            let [u, v, l, h] = if a.max {
                [x + 4, y + 4, bw - 8, bh - 8]
            } else {
                [x + fit(dx), y + fit(dy), fit(rw), fit(rh)]
            };
            let l = l.min(3000);
            let h = h.min(1500);
            if l < 1 || h < 1 {
                continue;
            }
            grad(dc, [u, v, l, h], mix(p[49], c, 0.32), mix(p[50], c, 0.15));
            frame(dc, [u, v, l, h], c);
            if j == sel {
                frame(dc, [u + 1, v + 1, l - 2, h - 2], c)
            }
            text(dc, [u, v, l, h], window_label(a), p[48], 14, true);
        }
        let n = name.trim_start_matches(r"\\.\DISPLAY");
        let tag = if n.is_empty() {
            (i + 1).to_string()
        } else {
            n.into()
        };
        fill(dc, [x + 4, y + 4, (bw - 8).min(105), 20], p[45]);
        text(
            dc,
            [x + 7, y + 4, bw - 10, 20],
            &format!("Display {tag}{}", if *primary { " · Main" } else { "" }),
            p[46],
            12,
            false,
        );
        text(
            dc,
            [x + 2, y + bh - 23, bw - 4, 20],
            &format!("{} × {}", b.right - b.left, b.bottom - b.top),
            p[47],
            12,
            true,
        );
        RestoreDC(dc, state);
    }
}
impl Ui {
    unsafe fn paint(&mut self, dc: HDC) {
        if let Some(g) = self.gallery {
            self.draw_gallery(dc, g);
            return;
        }
        let p = colors(&self.d.theme);
        self.hit.clear();
        let style = self.d.theme.base;
        let hover = self.hover;
        let hits = &mut self.hit;
        let mut button = |id: usize, r: Rect, label: &str, kind: usize| {
            let [a, b, f, l] = match kind {
                1 => [10, 11, 12, 13],
                2 => [30, 30, 31, 17],
                3 => [14, 15, 23, 17],
                4 => [21, 21, 22, 17],
                5 => [18, 18, 16, 17],
                _ => [14, 15, 16, 17],
            };
            let hl = hover == id;
            grad(dc, r, if hl { mix(p[a], p[19], 0.16) } else { p[a] }, p[b]);
            if style >= 25 {
                rounded(
                    dc,
                    r,
                    [4, 10, 18, 26, 8][style % 5],
                    if hl { mix(p[a], p[19], 0.18) } else { p[a] },
                    p[if hl { 24 } else { l }],
                );
                if r[2] > 100 {
                    fill(dc, [r[0] + 7, r[1] + r[3] / 2 - 4, 2, 8], p[f]);
                }
            } else {
                frame(dc, r, p[if hl { 24 } else { l }]);
            }
            text(dc, [r[0] + 5, r[1], r[2] - 10, r[3]], label, p[f], 15, true);
            if kind != 4 {
                hits.push((r, id))
            }
        };
        let card = |r: Rect, title: &str| {
            grad(dc, r, p[2], p[3]);
            if (25..50).contains(&style) {
                let glyph = [
                    "✦", "ϟ", "❧", "◉", "⌖", "≈", "✿", "♜", "⚙", "❄", "▲", "♦", "⌨", "⚠", "◆", "ᛟ",
                    "★", "♣", "◎", "◭", "⚑", "⚓", "✧", "☠", "☀",
                ][style - 25];
                let end = if r[2] < 240 {
                    r[0] + r[2] - 36
                } else {
                    r[0] + 200
                };
                text(dc, [end, r[1] + 8, 31, 30], glyph, p[8], 19, true);
                if r[2] > 500 {
                    for i in 0..26 {
                        let x = r[0] + 245 + i * 10;
                        let len = 3 + ((style as i32 * 7 + i * 13) % 16);
                        fill(
                            dc,
                            [x, r[1] + 22 - len / 2, 4, len],
                            mix(p[2], p[9], 0.15 + 0.4 * (1. - (i as f64 / 25.))),
                        );
                    }
                }
            }
            frame(dc, r, p[5]);
            fill(dc, [r[0] + 16, r[1], 79, 2], p[35]);
            text(
                dc,
                [r[0] + 16, r[1] + 8, r[2] - 32, 31],
                title,
                p[6],
                19,
                false,
            );
        };
        grad(dc, [0, 0, 1160, 720], p[0], p[1]);
        scene(dc, [368, 5, 490, 73], style, &p);
        DrawIconEx(dc, 21, 12, logo_icon(58), 58, 58, 0, 0, DI_NORMAL);
        text(dc, [90, 8, 400, 35], "Gator Lock", p[6], 30, false);
        let palette = BASE
            .lines()
            .nth(self.d.theme.base)
            .unwrap_or("Custom")
            .split('|')
            .next()
            .unwrap();
        text(
            dc,
            [91, 44, 270, 22],
            &format!(
                "{}   •   v0.12 Rust",
                if self.d.active.is_empty() {
                    palette
                } else {
                    &self.d.active
                }
            ),
            p[7],
            14,
            false,
        );
        button(
            1,
            [886, 23, 128, 38],
            "Dashboard",
            (self.page == 0) as usize,
        );
        button(
            2,
            [1024, 23, 114, 38],
            "Settings",
            (self.page != 0) as usize,
        );
        if self.page == 0 {
            card([22, 83, 220, 594], "Layout controls");
            card([256, 83, 882, 275], "Monitor layout");
            card([256, 371, 882, 306], "Saved windows");
            monitors(dc, &p, &self.d, self.selected);
            text(
                dc,
                [39, 126, 180, 24],
                if self.d.locked {
                    "●   LOCKED"
                } else {
                    "○   UNLOCKED"
                },
                p[if self.d.locked { 35 } else { 36 }],
                15,
                false,
            );
            for (i, s) in [
                "Save layout",
                if self.d.locked {
                    "Unlock"
                } else {
                    "Lock layout"
                },
                "Restore",
                "Remove selected",
            ]
            .iter()
            .enumerate()
            {
                button(
                    10 + i,
                    [38, 165 + 55 * i as i32, 188, 44],
                    s,
                    match i {
                        0 if self.d.locked => 4,
                        0 => 1,
                        3 => 3,
                        _ => 0,
                    },
                );
            }
            text(dc, [38, 532, 184, 28], "Lock / unlock", p[7], 13, false);
            text(
                dc,
                [38, 558, 190, 25],
                &shortcut(self.d.keys[0]),
                p[6],
                15,
                false,
            );
            text(dc, [38, 598, 184, 28], "Save layout", p[7], 13, false);
            text(
                dc,
                [38, 624, 190, 25],
                &shortcut(self.d.keys[1]),
                p[6],
                15,
                false,
            );
            fill(dc, [273, 415, 846, 179], p[25]);
            if self.d.apps.is_empty() {
                text(
                    dc,
                    [273, 445, 845, 100],
                    "Choose an open window below to start your layout.",
                    p[7],
                    16,
                    true,
                )
            }
            button(
                20,
                [799, 379, 220, 29],
                if self.start {
                    "Windows startup   •   On"
                } else {
                    "Windows startup   •   Off"
                },
                5,
            );
            button(18, [1033, 379, 39, 28], "▲", 5);
            button(19, [1079, 379, 39, 28], "▼", 5);
            let a = self.open.get(self.index);
            let label = a
                .map(|a| format!("{}   |   {}    ▾", picker_label(a), a.title))
                .unwrap_or("Choose a window    ▾".into());
            text(
                dc,
                [274, 598, 800, 22],
                "Choose an open window",
                p[7],
                13,
                false,
            );
            button(14, [273, 626, 599, 36], &label, 2);
            button(15, [881, 626, 102, 36], "Refresh", 0);
            button(
                16,
                [992, 626, 129, 36],
                if a.is_some_and(|x| self.d.apps.iter().any(|s| same_position(s, x))) {
                    "Use window"
                } else {
                    if a.is_some_and(|x| x.discord_popup) {
                        "Add pop-out"
                    } else {
                        "Add app"
                    }
                },
                1,
            );
            for (i, a) in self.d.apps.iter().enumerate().skip(self.scroll).take(3) {
                let y = 416 + 60 * (i - self.scroll) as i32;
                let r = [274, y, 844, 54];
                let on = i == self.selected;
                fill(dc, r, p[if on { 27 } else { 26 }]);
                frame(dc, r, p[if on { 29 } else { 28 }]);
                self.hit.push((r, i + 1000));
                let startup_area = [903, y + 6, 204, 42];
                if a.discord_popup {
                    text(dc, startup_area, "Manual pop-out", p[7], 14, true);
                } else {
                    let checked = a.startup_selected();
                    let action = 100_000 + i;
                    let border = if self.hover == action { p[9] } else { p[5] };
                    let track = if checked { p[37] } else { mix(p[4], p[6], 0.2) };
                    text(
                        dc,
                        [904, y + 6, 137, 42],
                        if checked {
                            "Startup   On"
                        } else {
                            "Startup   Off"
                        },
                        p[6],
                        14,
                        true,
                    );
                    rounded(dc, [1047, y + 15, 48, 24], 24, track, border);
                    rounded(
                        dc,
                        [if checked { 1074 } else { 1050 }, y + 18, 18, 18],
                        18,
                        if checked { p[38] } else { p[6] },
                        track,
                    );
                    self.hit.push((startup_area, action));
                }
                let mut sh: SHFILEINFOW = std::mem::zeroed();
                SHGetFileInfoW(
                    w(&a.path).as_ptr(),
                    0,
                    &mut sh,
                    std::mem::size_of_val(&sh) as _,
                    SHGFI_ICON,
                );
                if sh.hIcon != 0 {
                    DrawIconEx(dc, 287, y + 11, sh.hIcon, 32, 32, 0, 0, 3);
                    DestroyIcon(sh.hIcon);
                } else {
                    fill(dc, [287, y + 12, 30, 30], p[34]);
                }
                text(dc, [334, y + 3, 550, 25], window_label(a), p[6], 16, false);
                let [x, y0, b, h] = a.rect;
                let pos = if a.wait {
                    "Choose the main window again".into()
                } else if a.max {
                    "Maximized".into()
                } else {
                    format!("{b} × {h}   @   {x}, {y0}")
                };
                text(
                    dc,
                    [334, y + 27, 550, 23],
                    &format!(
                        "{}   •   {pos}",
                        a.screen.replace(r"\\.\DISPLAY", "Display ")
                    ),
                    p[7],
                    13,
                    false,
                );
            }
        } else {
            card([22, 83, 1116, 594], "Settings");
            button(
                3,
                [42, 133, 142, 38],
                "Preferences",
                (self.page == 1) as usize,
            );
            button(4, [195, 133, 112, 38], "Theme", (self.page == 2) as usize);
            if self.page == 1 {
                text(dc, [44, 195, 480, 30], "Startup", p[6], 20, false);
                text(
                    dc,
                    [44, 298, 470, 33],
                    "Keyboard shortcuts",
                    p[6],
                    20,
                    false,
                );
                text(dc,[44,336,970,30],"Choose modifiers and a key for each action. Function keys can also be used on their own.",p[7],15,false);
                button(21, [44, 550, 156, 41], "Reset defaults", 5);
                button(22, [212, 550, 184, 41], "Apply shortcuts", 1);
                for i in 0..2 {
                    let y = 388 + i as i32 * 68;
                    let k = self.keys[i];
                    text(
                        dc,
                        [44, y, 190, 38],
                        if i == 0 {
                            "Lock / unlock layout"
                        } else {
                            "Save layout"
                        },
                        p[6],
                        16,
                        false,
                    );
                    button(
                        30 + i,
                        [611, y, 124, 38],
                        &format!("{}   ▾", shortcut((0, k.1))),
                        2,
                    );
                    text(dc, [761, y, 338, 38], &shortcut(k), p[35], 17, false);
                }
                for i in 0..9 {
                    let j = i % 4;
                    let (x, y, on, label) = if i == 8 {
                        (
                            44,
                            240,
                            self.start,
                            "Start Gator Lock and selected apps at Windows sign-in",
                        )
                    } else {
                        (
                            245 + j as i32 * 89,
                            388 + (i / 4) as i32 * 68,
                            self.keys[i / 4].0 & [2, 1, 4, 8][j] != 0,
                            ["Ctrl", "Alt", "Shift", "Win"][j],
                        )
                    };
                    let r = [x, y + 9, 20, 20];
                    fill(dc, r, p[if on { 37 } else { 30 }]);
                    frame(dc, r, p[39]);
                    if on {
                        text(dc, r, "✓", p[38], 16, true)
                    }
                    text(
                        dc,
                        [x + 28, y, if i == 8 { 680 } else { 60 }, 38],
                        label,
                        p[40],
                        15,
                        false,
                    );
                    self.hit.push((
                        [x, y, if i == 8 { 520 } else { 87 }, 38],
                        if i == 8 { 20 } else { 40 + i },
                    ));
                }
            } else {
                let active = &self.d.active;
                let draft = active.is_empty();
                for (i, s) in ["Saved themes", "Current theme"].iter().enumerate() {
                    text(dc, [43, 189 + 46 * i as i32, 145, 36], s, p[6], 16, false);
                }
                button(
                    50,
                    [190, 189, 295, 36],
                    &format!(
                        "{}    ▾",
                        if draft {
                            "Current colours (draft)"
                        } else {
                            active
                        }
                    ),
                    2,
                );
                button(51, [496, 189, 84, 36], "Save", 1);
                button(52, [590, 189, 100, 36], "Save As", 0);
                button(53, [700, 189, 96, 36], "Delete", if draft { 4 } else { 3 });
                text(
                    dc,
                    [817, 189, 220, 36],
                    if draft {
                        "Draft"
                    } else if self.d.saved.get(active) == Some(&self.d.theme) {
                        "Saved"
                    } else {
                        "Edited"
                    },
                    p[7],
                    15,
                    false,
                );
                text(dc, [190, 235, 295, 36], palette, p[6], 16, false);
                button(54, [496, 235, 164, 36], "Other Themes", 1);
                button(56, [670, 235, 172, 36], "Premium Themes", 1);
                button(55, [852, 235, 164, 36], "Reset all colours", 5);
                text(
                    dc,
                    [44, 279, 840, 30],
                    "Select a swatch to open the colour wheel. Drafts save automatically.",
                    p[7],
                    14,
                    false,
                );
                for (i, g) in GROUPS.iter().enumerate() {
                    let x = 43 + (i % 2) as i32 * 540;
                    let y = 316 + (i / 2) as i32 * 115;
                    let r = [x, y, 526, 102];
                    fill(dc, r, p[4]);
                    frame(dc, r, p[if hover == 100 + i { 9 } else { 5 }]);
                    fill(dc, [x + 16, y + 18, 66, 66], p[g.roles[0]]);
                    frame(dc, [x + 16, y + 18, 66, 66], p[5]);
                    text(dc, [x + 100, y + 19, 322, 30], g.label, p[6], 19, false);
                    text(dc, [x + 100, y + 50, 322, 30], g.help, p[7], 15, false);
                    let changed = g.roles.iter().any(|r| self.d.theme.colors.contains_key(r));
                    button(
                        200 + i,
                        [x + 434, y + 34, 76, 34],
                        "Reset",
                        if changed { 5 } else { 4 },
                    );
                }
                for i in 0..GROUPS.len() {
                    self.hit.push((
                        [
                            43 + (i % 2) as i32 * 540,
                            316 + (i / 2) as i32 * 115,
                            428,
                            102,
                        ],
                        100 + i,
                    ));
                }
            }
        }
        let update_rect = [944, 682, 194, 33];
        rounded(
            dc,
            update_rect,
            10,
            if self.hover == 57 { p[8] } else { p[4] },
            p[8],
        );
        text(
            dc,
            update_rect,
            self.updater.label(),
            if self.hover == 57 { p[12] } else { p[6] },
            15,
            true,
        );
        self.hit.push((update_rect, 57));
        text(dc, [24, 680, 900, 34], &self.note, p[7], 14, false);
        if self.picker.is_some() || self.name.is_some() {
            self.hit.clear();
            let mut action = |id, r: Rect, s: &str| {
                fill(dc, r, if id == 60 { 0xb8fb31 } else { 0x20354a });
                text(
                    dc,
                    r,
                    s,
                    if id == 60 { 0x071623 } else { 0xffffff },
                    16,
                    true,
                );
                self.hit.push((r, id));
            };
            if let Some((role, hue, sat, v)) = self.picker {
                let r = [298, 134, 564, 450];
                fill(dc, r, 0x101c2c);
                frame(dc, r, 0x37a6ff);
                text(
                    dc,
                    [322, 150, 513, 34],
                    GROUPS[role].label,
                    0xffffff,
                    21,
                    false,
                );
                wheel(dc, hue, sat, v);
                for (i, (name, col)) in [
                    ("Current", p[GROUPS[role].roles[0]]),
                    ("New", hsv(hue, sat, v)),
                ]
                .iter()
                .enumerate()
                {
                    let x = 635 + 100 * i as i32;
                    text(dc, [x, 205, 92, 30], name, 0xffffff, 15, false);
                    fill(dc, [x, 240, 92, 76], *col);
                    frame(dc, [x, 240, 92, 76], 0x57718a);
                }
                text(dc, [635, 351, 195, 30], "Brightness", 0xffffff, 16, false);
                action(61, [612, 519, 102, 41], "Cancel");
                action(60, [721, 519, 124, 41], "Apply colour");
            } else if let Some(name) = &self.name {
                let r = [355, 244, 450, 210];
                fill(dc, r, 0x101c2c);
                frame(dc, r, 0x37a6ff);
                text(
                    dc,
                    [379, 266, 390, 36],
                    "Save theme as",
                    0xffffff,
                    21,
                    false,
                );
                fill(dc, [379, 318, 402, 42], 0x070e19);
                text(
                    dc,
                    [389, 318, 380, 42],
                    &format!("{name}│"),
                    0xffffff,
                    16,
                    false,
                );
                action(61, [552, 387, 106, 41], "Cancel");
                action(60, [668, 387, 113, 41], "Save");
            }
        }
    }
    unsafe fn persist(&mut self) {
        if let Err(e) = save(&self.dir, &self.d) {
            self.note = format!("Save failed: {e}")
        }
        tray(self.h, NIM_MODIFY, self.d.locked);
    }
    unsafe fn restore(&mut self, sign_in: bool) {
        let open = windows();
        let mut failed = vec![];
        for a in &self.d.apps {
            if !a.should_launch(sign_in, self.start, &open) {
                continue;
            }
            let p = Path::new(&a.path);
            if !p.is_absolute()
                || !a.path.to_ascii_lowercase().ends_with(".exe")
                || !p.is_file()
                || Command::new(p)
                    .current_dir(p.parent().unwrap())
                    .spawn()
                    .is_err()
            {
                failed.push(app(&a.path).to_string())
            }
        }
        self.retry = Instant::now() + Duration::from_secs(20);
        sync(&mut self.d, 2);
        self.note = if failed.is_empty() {
            "Restoring windows for 20 seconds.".into()
        } else {
            format!("Could not start {}", failed.join(", "))
        };
    }
    fn scroll_by(&mut self, delta: i32) {
        let max = match self.page {
            0 => self.d.apps.len().saturating_sub(3),
            _ => 0,
        };
        self.scroll = self.scroll.saturating_add_signed(delta as isize).min(max)
    }
    unsafe fn click(&mut self, id: usize) {
        let h = self.h;
        let d = &mut self.d;
        match id {
            1..=4 => {
                self.page = match id {
                    1 => 0,
                    2 => self.settings,
                    3 => 1,
                    _ => 2,
                };
                if self.page != 0 {
                    self.settings = self.page
                }
                self.scroll = 0;
                return;
            }
            10 => {
                if d.locked {
                    self.note = "Unlock before saving.".into();
                    return;
                }
                self.retry = Instant::now();
                let n = sync(d, 1);
                self.note = format!(
                    "Saved {n} of {} positions. Unavailable windows kept their saved positions.",
                    d.apps.len()
                );
            }
            11 => {
                if d.apps.is_empty() {
                    self.note = "Add a window first.".into();
                    return;
                }
                self.retry = Instant::now();
                d.locked = !d.locked;
                if d.locked {
                    sync(d, 2);
                }
                self.note = if d.locked {
                    "Layout locked"
                } else {
                    "Layout unlocked"
                }
                .into();
            }
            12 => {
                self.restore(false);
                return;
            }
            13 => {
                if self.selected >= d.apps.len() {
                    return;
                }
                d.apps.remove(self.selected);
                self.selected = self.selected.min(d.apps.len().saturating_sub(1));
                self.scroll = self.scroll.min(d.apps.len().saturating_sub(3));
                if d.apps.is_empty() {
                    d.locked = false
                }
                self.note = "Window removed.".into();
            }
            14 | 15 => {
                self.open = windows();
                self.index = 0;
                if self.open.is_empty() {
                    self.note = "No eligible windows found.".into()
                } else if id == 14 {
                    if let Some(i) = menu(
                        h,
                        self.open
                            .iter()
                            .map(|a| {
                                format!(
                                    "{}  |  {}",
                                    picker_label(a),
                                    a.title.chars().take(90).collect::<String>()
                                )
                            })
                            .collect(),
                    ) {
                        self.index = i
                    }
                }
                return;
            }
            16 => {
                let Some(old) = self.open.get(self.index) else {
                    return;
                };
                let handle = old.id.unwrap().0;
                let Some(new) = capture(handle)
                    .filter(|x| x.id == old.id && same_position(old, x) && IsIconic(handle) == 0)
                else {
                    self.note = "Show the window and refresh first.".into();
                    return;
                };
                if let Some(i) = d.apps.iter().position(|a| same_position(a, &new)) {
                    if msg(h, "Use this window for the existing position?", MB_YESNO) != IDYES {
                        return;
                    }
                    let a = &mut d.apps[i];
                    a.title = new.title;
                    a.class = new.class;
                    a.id = new.id;
                    a.wait = false;
                    self.selected = i;
                } else {
                    self.selected = d.apps.len();
                    d.apps.push(new)
                }
                self.scroll = self.selected.saturating_sub(2);
                self.note = "Window saved.".into();
            }
            18 | 19 => {
                self.scroll_by(if id == 18 { -1 } else { 1 });
                return;
            }
            20 => {
                if startup(Some(!self.start)) {
                    self.start = !self.start;
                    self.note = if self.start {
                        "Windows startup enabled for selected apps."
                    } else {
                        "Windows startup off. Your app selections are saved."
                    }
                    .into()
                } else {
                    self.note = "Could not change startup.".into()
                }
                return;
            }
            21 => {
                self.keys = Data::default().keys;
                self.note = "Click Apply shortcuts to save the defaults.".into();
                return;
            }
            22 => {
                if !valid(self.keys) {
                    self.note =
                        "Choose distinct shortcuts. Only function keys can be used alone.".into();
                    return;
                }
                if !bind(h, self.keys) {
                    self.note = if bind(h, d.keys) {
                        "Shortcut unavailable. Previous bindings restored."
                    } else {
                        "Shortcut conflict. Select another combination."
                    }
                    .into();
                    return;
                }
                d.keys = self.keys;
                self.note = "Shortcuts saved.".into();
            }
            30 | 31 => {
                let k = keys();
                if let Some(i) = menu(h, k.iter().map(|x| x.1.clone()).collect()) {
                    self.keys[id - 30].1 = k[i].0
                }
                return;
            }
            40..=47 => {
                let n = id - 40;
                self.keys[n / 4].0 ^= [2, 1, 4, 8][n % 4];
                return;
            }
            50 => {
                let names: Vec<_> = d.saved.keys().cloned().collect();
                if names.is_empty() {
                    self.note = "Use Save As to name your first theme.".into();
                    return;
                }
                let Some(i) = menu(h, names.clone()) else {
                    return;
                };
                if d.saved.get(&d.active)!=Some(&d.theme)&&msg(h,"Replace current draft with this theme? Use Save As first if you want to keep your edits.",MB_YESNO|MB_DEFBUTTON2)!=IDYES{return}
                d.active = names[i].clone();
                d.theme = d.saved[&d.active].clone();
                self.note = "Theme loaded.".into();
            }
            51 if !d.active.is_empty() => {
                d.saved.insert(d.active.clone(), d.theme.clone());
                self.note = "Theme updated.".into();
            }
            51 | 52 => {
                self.name = Some(String::new());
                return;
            }
            53 => {
                if d.active.is_empty()
                    || msg(
                        h,
                        &format!(
                            "Delete “{}”? Current colours will stay as a draft.",
                            d.active
                        ),
                        MB_YESNO | MB_DEFBUTTON2,
                    ) != IDYES
                {
                    return;
                }
                d.saved.remove(&d.active);
                d.active.clear();
                self.note = "Theme deleted.".into();
            }
            57 => {
                self.update_click();
                return;
            }
            54 | 56 => {
                self.gallery = Some(if id == 54 {
                    Gallery::open(&d.theme)
                } else {
                    Gallery::group(&d.theme, true)
                });
                self.hit.clear();
                return;
            }
            300..=324 => {
                if let Some(g) = self.gallery.as_mut() {
                    g.select(id - 300);
                }
                return;
            }
            326 => {
                self.gallery = None;
                self.hit.clear();
                return;
            }
            325 => {
                let Some(g) = self.gallery else { return };
                let next = g.preview(&d.theme);
                if d.theme != next
                    && !d.theme.colors.is_empty()
                    && d.saved.get(&d.active) != Some(&d.theme)
                    && msg(
                        h,
                        "Replace your unsaved colour edits? Saved themes will stay unchanged.",
                        MB_YESNO | MB_DEFBUTTON2,
                    ) != IDYES
                {
                    return;
                }
                self.gallery = None;
                self.hit.clear();
                if next == d.theme {
                    return;
                }
                d.theme = next;
                d.active.clear();
                self.note = "Theme applied. Use Save As to create a custom profile.".into();
            }
            55 => {
                let base = d.theme.base;
                if !d.theme.colors.is_empty()
                    && msg(h, "Reset all custom colours?", MB_YESNO | MB_DEFBUTTON2) != IDYES
                {
                    return;
                }
                d.theme = Theme {
                    base,
                    ..Default::default()
                };
                self.note = "Theme applied.".into();
            }
            60 => {
                if let Some((i, hue, s, v)) = self.picker.take() {
                    d.theme.change_group(i, Some(hsv(hue, s, v)));
                    self.note = "Draft saved.".into();
                } else if let Some(n) = &self.name {
                    let name = n.trim().to_string();
                    if name.is_empty()
                        || d.saved
                            .keys()
                            .any(|x| x.to_lowercase() == name.to_lowercase())
                    {
                        msg(h, "Enter a unique theme name.", 0);
                        return;
                    }
                    d.saved.insert(name.clone(), d.theme.clone());
                    d.active = name;
                    self.name = None;
                    self.note = "Theme saved.".into();
                }
            }
            61 => {
                self.picker = None;
                self.name = None;
                return;
            }
            100..=105 => {
                let i = id - 100;
                let (h, s, v) = unpack(colors(&d.theme)[GROUPS[i].roles[0]]);
                self.picker = Some((i, h, s, v));
                return;
            }
            200..=205 => {
                d.theme.change_group(id - 200, None);
                self.note = "Colour reset.".into();
            }
            100_000.. => {
                let Some(a) = d.apps.get_mut(id - 100_000) else {
                    return;
                };
                if a.discord_popup {
                    return;
                }
                a.skip_startup = !a.skip_startup;
                self.note = if !self.start {
                    "Selection saved. Windows startup is off for all apps."
                } else if a.skip_startup {
                    "Gator Lock will skip this app at sign-in."
                } else {
                    "Gator Lock will launch this app at sign-in."
                }
                .into();
            }
            1000.. => {
                self.selected = id - 1000;
                return;
            }
            _ => return,
        }
        self.persist()
    }
    fn adjust(&mut self, x: i32, y: i32) {
        if let Some((_, h, s, v)) = &mut self.picker {
            if self.drag == 1 {
                let dx = (x - 466) as f64;
                let dy = (345 - y) as f64;
                *h = dy.atan2(dx) * 3. / std::f64::consts::PI;
                *s = (dx.hypot(dy) / 143.).min(1.)
            }
            if self.drag == 2 {
                *v = ((x - 635).clamp(0, 192) * 255 / 192) as u32
            }
        }
    }
}
unsafe fn wheel(dc: HDC, h: f64, s: f64, v: u32) {
    use std::f64::consts::PI;
    static PIX: std::sync::OnceLock<Vec<u32>> = std::sync::OnceLock::new();
    let pixels = PIX.get_or_init(|| {
        (-143..=143)
            .flat_map(|y| {
                (-143..=143).map(move |x| {
                    let (x, y) = (x as f64, y as f64);
                    let r = x.hypot(y) / 143.;
                    if r > 1. {
                        0x101c2c
                    } else {
                        hsv((-y).atan2(x) * 3. / PI, r, 255)
                    }
                })
            })
            .collect()
    });
    let mut b: BITMAPINFO = std::mem::zeroed();
    b.bmiHeader.biSize = 40;
    b.bmiHeader.biWidth = 287;
    b.bmiHeader.biHeight = -287;
    b.bmiHeader.biPlanes = 1;
    b.bmiHeader.biBitCount = 32;
    StretchDIBits(
        dc,
        323,
        202,
        287,
        287,
        0,
        0,
        287,
        287,
        pixels.as_ptr() as _,
        &b,
        0,
        SRCCOPY,
    );
    let x = 466 + (143. * s * (h * PI / 3.).cos()) as i32;
    let y = 345 - (143. * s * (h * PI / 3.).sin()) as i32;
    frame(dc, [x - 6, y - 6, 13, 13], 0);
    frame(dc, [x - 5, y - 5, 11, 11], 0xffffff);
    for i in 0..193 {
        fill(dc, [635 + i, 391, 1, 24], hsv(h, s, (i * 255 / 192) as u32))
    }
    frame(dc, [633 + (v * 192 / 255) as i32, 387, 6, 32], 0xffffff);
}
unsafe fn size(h: HWND) -> (i32, i32) {
    let mut r = std::mem::zeroed();
    GetClientRect(h, &mut r);
    (r.right.max(1), r.bottom.max(1))
}
unsafe extern "system" fn proc(h: HWND, m: u32, k: usize, l: isize) -> isize {
    if m == WM_SYSCOMMAND && matches!((k as u32) & 0xfff0, SC_MAXIMIZE | SC_SIZE) {
        return 0;
    }
    if m == WM_ERASEBKGND {
        return 1;
    }
    if m == WM_CLOSE {
        ShowWindow(h, SW_HIDE);
        return 0;
    }
    if m == WM_DESTROY {
        tray(h, NIM_DELETE, false);
        UnregisterHotKey(h, 1);
        UnregisterHotKey(h, 2);
        PostQuitMessage(0);
        return 0;
    }
    if m == WM_PAINT {
        let mut ps = std::mem::zeroed();
        let dc = BeginPaint(h, &mut ps);
        UI.with(|u| {
            if let Ok(mut g) = u.try_borrow_mut() {
                if let Some(a) = g.as_mut() {
                    let mem = CreateCompatibleDC(dc);
                    let bmp = CreateCompatibleBitmap(dc, 1160, 720);
                    let old = SelectObject(mem, bmp);
                    a.paint(mem);
                    let (width, height) = size(h);
                    SetStretchBltMode(dc, HALFTONE);
                    SetBrushOrgEx(dc, 0, 0, null_mut());
                    StretchBlt(dc, 0, 0, width, height, mem, 0, 0, 1160, 720, SRCCOPY);
                    SelectObject(mem, old);
                    DeleteObject(bmp);
                    DeleteDC(mem);
                }
            }
        });
        EndPaint(h, &ps);
        return 0;
    }
    if !matches!(
        m,
        WM_TIMER
            | WM_HOTKEY
            | WM_MOUSEWHEEL
            | WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_MOUSEMOVE
            | WM_KEYDOWN
            | WM_CHAR
            | WM_SIZE
            | WM_CAPTURECHANGED
    ) && m != WM_APP + 1
    {
        return DefWindowProcW(h, m, k, l);
    }
    UI.with(|u| {
        let Ok(mut ui) = u.try_borrow_mut() else {
            return;
        };
        let Some(a) = ui.as_mut() else { return };
        let (width, height) = size(h);
        let x = l as i16 as i32 * 1160 / width;
        let y = (l >> 16) as i16 as i32 * 720 / height;
        let hit = a
            .hit
            .iter()
            .rev()
            .find(|q| inside(q.0, x, y))
            .map_or(0, |q| q.1);
        match m {
            WM_TIMER => {
                if a.poll_updates() {
                    InvalidateRect(h, null(), 0);
                }
                if (a.d.locked || Instant::now() < a.retry) && GetAsyncKeyState(1) >= 0 {
                    sync(&mut a.d, 2);
                }
                return;
            }
            WM_HOTKEY => a.click(if k == 1 { 11 } else { 10 }),
            WM_MOUSEWHEEL if a.picker.is_none() && a.name.is_none() => {
                a.scroll_by(if (k >> 16) as i16 > 0 { -1 } else { 1 })
            }
            WM_LBUTTONDOWN => {
                if a.picker.is_some() {
                    a.drag = if (x - 466).pow(2) + (y - 345).pow(2) <= 144 * 144 {
                        1
                    } else if inside([630, 380, 205, 48], x, y) {
                        2
                    } else {
                        0
                    };
                    if a.drag != 0 {
                        SetCapture(h);
                        a.adjust(x, y)
                    }
                }
                if hit != 0 {
                    a.click(hit);
                }
            }
            WM_MOUSEMOVE => {
                if a.drag != 0 {
                    a.adjust(x, y)
                } else if hit != a.hover {
                    a.hover = hit
                } else {
                    return;
                }
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                a.drag = 0;
                if m == WM_LBUTTONUP {
                    ReleaseCapture();
                }
                return;
            }
            WM_KEYDOWN if a.gallery.is_some() => match k {
                27 => a.click(326),
                13 => a.click(325),
                37..=40 => a.gallery.as_mut().unwrap().step([-1, -5, 1, 5][k - 37]),
                _ => return,
            },
            WM_KEYDOWN => {
                if k == 27 {
                    a.click(61)
                } else if k == 13 {
                    a.click(60)
                } else if let Some((_, h, s, v)) = &mut a.picker {
                    match k {
                        37 => *h -= 1. / 60.,
                        39 => *h += 1. / 60.,
                        38 => *s = (*s + 0.01).min(1.),
                        40 => *s = (*s - 0.01).max(0.),
                        33 => *v = (*v + 1).min(255),
                        34 => *v = v.saturating_sub(1),
                        _ => {}
                    }
                }
            }
            WM_CHAR => {
                if let Some(n) = &mut a.name {
                    if k == 8 {
                        n.pop();
                    } else if let Some(c) = char::from_u32(k as u32) {
                        if !c.is_control() && n.chars().count() < 48 {
                            n.push(c)
                        }
                    }
                }
            }
            WM_SIZE => {}
            _ if m == WM_APP + 1 => {
                let op = match l as u32 {
                    WM_LBUTTONDBLCLK => Some(0),
                    WM_RBUTTONUP => menu(
                        h,
                        vec![
                            "Open Gator Lock".into(),
                            "Lock / unlock".into(),
                            "Exit".into(),
                        ],
                    ),
                    _ => None,
                };
                match op {
                    Some(0) => {
                        ShowWindow(h, SW_RESTORE);
                        ShowWindow(h, SW_SHOW);
                        SetForegroundWindow(h);
                        a.open = windows();
                        a.index = 0;
                    }
                    Some(1) => a.click(11),
                    Some(2) => {
                        DestroyWindow(h);
                        return;
                    }
                    _ => return,
                }
            }
            _ => return,
        }
        InvalidateRect(h, null(), 0);
    });
    0
}
pub unsafe fn run() {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let mutex = CreateMutexW(null(), 0, w(r"Local\GatorLock_1").as_ptr());
    if mutex == 0 || GetLastError() == ERROR_ALREADY_EXISTS {
        msg(
            0,
            "Exit the running copy of Gator Lock from its tray icon first.",
            0,
        );
        return;
    }
    let Some(root) = std::env::var_os("LOCALAPPDATA") else {
        msg(0, "Local application data unavailable.", 0);
        return;
    };
    let dir = PathBuf::from(root).join("GatorLock");
    if let Err(e) = fs::create_dir_all(&dir) {
        msg(0, &e.to_string(), 0);
        return;
    }
    let mut d = match load(&dir) {
        Ok(d) => d,
        Err(e) => {
            msg(
                0,
                &format!("Could not read settings. No files changed. {e}"),
                0,
            );
            return;
        }
    };
    let inst = GetModuleHandleW(null());
    let class = w("GatorLockRust011");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(proc),
        hInstance: inst,
        hIcon: LoadIconW(inst, 1 as _),
        hCursor: LoadCursorW(0, IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassW(&wc);
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut outer = RECT {
        left: 0,
        top: 0,
        right: 1160,
        bottom: 720,
    };
    AdjustWindowRectExForDpi(&mut outer, style, 0, 0, GetDpiForSystem());
    let work = info(MonitorFromPoint(
        POINT { x: 0, y: 0 },
        MONITOR_DEFAULTTOPRIMARY,
    ))
    .2;
    let fit = ((work.bottom - work.top - outer.bottom + outer.top + 720) as f64 / 720.)
        .min((work.right - work.left - outer.right + outer.left + 1160) as f64 / 1160.)
        .clamp(0.25, 1.);
    outer.right -= 1160 - (1160. * fit) as i32;
    outer.bottom -= 720 - (720. * fit) as i32;
    let h = CreateWindowExW(
        0,
        class.as_ptr(),
        w("Gator Lock").as_ptr(),
        style,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        outer.right - outer.left,
        outer.bottom - outer.top,
        0,
        0,
        inst,
        null_mut(),
    );
    if h == 0 {
        msg(0, "Could not create the dashboard.", 0);
        return;
    }
    let boot = std::env::args().any(|x| x == "/start");
    let keys = d.keys;
    let note = if bind(h, keys) {
        format!(
            "Lock: {}      |      Save: {}",
            shortcut(keys[0]),
            shortcut(keys[1])
        )
    } else {
        "Shortcut unavailable. Open Settings to change it.".into()
    };
    for slot in &mut d.apps {
        if let Some((_, pid, start)) = slot.id {
            if !same_process(pid, start) {
                slot.id = None;
            }
        }
    }
    sync(&mut d, 0);
    tray(h, NIM_ADD, d.locked);
    let mut a = Ui {
        h,
        d,
        dir,
        page: 0,
        settings: 1,
        selected: 0,
        scroll: 0,
        open: windows(),
        index: 0,
        keys,
        start: startup(None),
        retry: Instant::now(),
        note,
        updater: updates::Updater::new(),
        hit: vec![],
        gallery: None,
        picker: None,
        name: None,
        hover: 0,
        drag: 0,
    };
    if boot {
        a.restore(true)
    }
    UI.with(|u| *u.borrow_mut() = Some(a));
    SetTimer(h, 1, 650, None);
    if !boot {
        ShowWindow(h, SW_SHOW);
    }
    let mut message = std::mem::zeroed();
    while GetMessageW(&mut message, 0, 0, 0) > 0 {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    CloseHandle(mutex);
}

unsafe fn same_process(pid: u32, start: u64) -> bool {
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if p == 0 {
        return false;
    }
    let mut times: [FILETIME; 4] = std::mem::zeroed();
    let t = times.as_mut_ptr();
    let ok = GetProcessTimes(p, t, t.add(1), t.add(2), t.add(3)) != 0;
    CloseHandle(p);
    ok && ((times[0].dwHighDateTime as u64) << 32 | times[0].dwLowDateTime as u64) == start
}

// Keep separate handles so the dashboard never stretches a cached tray icon.
unsafe fn logo_icon(size: i32) -> HICON {
    static DASHBOARD: std::sync::OnceLock<HICON> = std::sync::OnceLock::new();
    static TRAY: std::sync::OnceLock<HICON> = std::sync::OnceLock::new();
    let slot = if size == 58 { &DASHBOARD } else { &TRAY };
    *slot.get_or_init(|| {
        let module = GetModuleHandleW(null());
        let icon = LoadImageW(module, 1 as _, IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
        if icon == 0 {
            LoadIconW(module, 1 as _)
        } else {
            icon
        }
    })
}

fn window_label(a: &Slot) -> &str {
    if a.discord_popup {
        &a.title
    } else if is_discord(&a.path) {
        "Discord (main)"
    } else {
        app(&a.path)
    }
}
fn picker_label(a: &Slot) -> &str {
    if a.discord_popup {
        "Discord pop-out"
    } else {
        window_label(a)
    }
}

unsafe fn rounded(dc: HDC, [x, y, w, h]: Rect, r: i32, bg: u32, border: u32) {
    let pen = SelectObject(dc, GetStockObject(DC_PEN as _));
    let brush = SelectObject(dc, GetStockObject(DC_BRUSH as _));
    SetDCPenColor(dc, rgb(border));
    SetDCBrushColor(dc, rgb(bg));
    RoundRect(dc, x, y, x + w, y + h, r, r);
    SelectObject(dc, pen);
    SelectObject(dc, brush);
}
impl Ui {
    unsafe fn draw_gallery(&mut self, dc: HDC, g: Gallery) {
        self.hit.clear();
        let p = colors(&g.preview(&self.d.theme));
        grad(dc, [0, 0, 1160, 720], p[0], p[1]);
        scene(dc, [360, 5, 500, 72], g.preview(&self.d.theme).base, &p);
        DrawIconEx(dc, 24, 12, logo_icon(58), 58, 58, 0, 0, DI_NORMAL);
        text(dc, [95, 14, 440, 52], "Theme", p[6], 27, false);
        let close = [1080, 21, 48, 40];
        self.hit.push((close, 326));
        text(
            dc,
            close,
            "×",
            if self.hover == 326 { p[23] } else { p[6] },
            26,
            true,
        );
        text(dc, [30, 81, 117, 39], "Themes", p[8], 17, true);
        let custom = [157, 81, 135, 39];
        text(
            dc,
            custom,
            "Customize",
            if self.hover == 325 { p[6] } else { p[7] },
            17,
            true,
        );
        self.hit.push((custom, 325));
        fill(dc, [24, 123, 1112, 1], p[5]);
        fill(dc, [30, 121, 117, 3], p[8]);
        rounded(dc, [24, 143, 1112, 464], 18, p[2], p[5]);
        text(
            dc,
            [48, 154, 420, 38],
            if g.offset == 25 {
                "Premium Themes"
            } else {
                "Other Themes"
            },
            p[6],
            20,
            false,
        );
        text(
            dc,
            [900, 154, 206, 38],
            if g.offset == 25 {
                "25 free themes"
            } else {
                "25 built-in themes"
            },
            p[7],
            14,
            true,
        );
        for (i, line) in BASE.lines().skip(g.offset).take(25).enumerate() {
            let name = line.split('|').next().unwrap_or("");
            let q = colors(&Theme {
                base: i + g.offset,
                ..Default::default()
            });
            let id = 300 + i;
            let rect = Gallery::tile(i);
            let [x, y, w, h] = rect;
            self.hit.push((rect, id));
            let on = i == g.index;
            let bg = if on {
                mix(p[4], p[8], 0.12)
            } else if self.hover == id {
                mix(p[4], p[6], 0.09)
            } else {
                p[4]
            };
            rounded(
                dc,
                rect,
                16,
                bg,
                if on || self.hover == id { p[8] } else { p[5] },
            );
            if on {
                rounded(dc, [x + 1, y + 1, w - 2, h - 2], 15, bg, p[8]);
                text(dc, [x + w - 32, y + 5, 25, 25], "✓", p[8], 16, true);
            }
            if g.offset == 25 {
                scene(dc, [x + 10, y + 5, w - 46, 34], 25 + i, &q);
            } else {
                for (j, key) in [0, 4, 6, 9, 8].iter().enumerate() {
                    rounded(
                        dc,
                        [x + 52 + j as i32 * 18, y + 9, 28, 28],
                        28,
                        q[*key],
                        mix(bg, q[*key], 0.4),
                    );
                }
            }
            text(dc, [x + 4, y + 38, w - 8, 25], name, p[6], 15, true);
        }
        text(
            dc,
            [45, 631, 675, 30],
            "Choose a theme to preview it. Customize opens the colour editor.",
            p[6],
            16,
            false,
        );
        text(
            dc,
            [45, 663, 675, 26],
            "Arrow keys to browse     •     Enter to apply     •     Esc to cancel",
            p[7],
            14,
            false,
        );
        for (id, rect, label) in [
            (326, [799, 642, 130, 46], "Cancel"),
            (325, [941, 642, 172, 46], "Apply theme"),
        ] {
            let (bg, fg) = if id == 325 {
                (p[10], p[12])
            } else {
                (p[4], p[6])
            };
            rounded(
                dc,
                rect,
                14,
                if self.hover == id {
                    mix(bg, fg, 0.1)
                } else {
                    bg
                },
                if id == 325 { p[13] } else { p[5] },
            );
            text(dc, rect, label, fg, 16, true);
            self.hit.push((rect, id));
        }
    }
}

unsafe fn scene(dc: HDC, [x, y, w, h]: Rect, base: usize, p: &[u32; 56]) {
    if !(25..50).contains(&base) {
        return;
    }
    thread_local! {static ART:RefCell<BTreeMap<usize,([u32;56],Vec<u32>)>>=RefCell::new(BTreeMap::new());}
    ART.with(|store| {
        let mut cache = store.borrow_mut();
        let entry = cache
            .entry(base)
            .or_insert_with(|| (*p, art::banner(base - 25, p)));
        if entry.0 != *p {
            *entry = (*p, art::banner(base - 25, p));
        }
        let mut bi: BITMAPINFO = std::mem::zeroed();
        let b = &mut bi.bmiHeader;
        b.biSize = std::mem::size_of_val(b) as u32;
        b.biWidth = art::W;
        b.biHeight = -art::H;
        b.biPlanes = 1;
        b.biBitCount = 32;
        let mode = SetStretchBltMode(dc, HALFTONE);
        StretchDIBits(
            dc,
            x,
            y,
            w,
            h,
            0,
            0,
            art::W,
            art::H,
            entry.1.as_ptr().cast(),
            &bi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        SetStretchBltMode(dc, mode);
    });
}
impl Ui {
    unsafe fn update_click(&mut self) {
        if self.updater.busy() {
            return;
        }
        if let Some(o) = &self.updater.offer {
            if msg(self.h,&format!("Gator Lock {}\n\n{}\n\nDownload the installer and close Gator Lock to run setup? Your settings will be preserved.",o.tag,o.notes),MB_YESNO|MB_DEFBUTTON2)!=IDYES{return}
        }
        self.updater.start(true);
    }
    unsafe fn poll_updates(&mut self) -> bool {
        let Some(outcome) = self.updater.poll() else {
            return false;
        };
        match outcome {
            Err(e) => {
                if self.updater.manual {
                    self.note = e.into()
                }
            }
            Ok(updates::Event::Checked(offer)) => {
                self.updater.offer = offer;
                if self.updater.offer.is_some() {
                    self.note =
                        "A new release is available. Click Update available for details.".into();
                    if self.updater.manual {
                        self.update_click()
                    }
                } else if self.updater.manual {
                    self.note = "Gator Lock is up to date.".into()
                }
            }
            Ok(updates::Event::Ready(path)) => {
                if save(&self.dir, &self.d).is_err() {
                    self.note = "Cannot save settings. Installation cancelled.".into()
                } else if Command::new(path).spawn().is_ok() {
                    DestroyWindow(self.h);
                } else {
                    self.note = "Could not start the installer.".into()
                }
            }
        }
        true
    }
}
