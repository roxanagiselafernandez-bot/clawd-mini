//! Floating Clawd: a tiny always-on-top layered window, pure Win32.
//!
//! Shows while the Claude app is not the foreground window. It wakes on
//! foreground changes (a WinEvent hook, no polling) and animates on a timer
//! only while visible. The mod writes the mood to a small JSON file, read only
//! when its write time changes.
#![windows_subsystem = "windows"]

mod sprite;

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use sprite::{Mood, H, W};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TICK_MS: u32 = 380;
const MENU_ALWAYS: usize = 1;
const MENU_CLOSE: usize = 2;
const BUBBLE: u32 = 0xFF20_1E1C;
const LABEL: u32 = 0xFFD9_7757;
const NAME_EVERY: u32 = 8;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

struct App {
    hwnd: HWND,
    state_path: Vec<u16>,
    pos_path: String,
    id: String,
    sessions_dir: std::path::PathBuf,
    name_file: Option<std::path::PathBuf>,
    name: Vec<u16>,
    mood: Mood,
    sleepy: bool,
    text: Vec<u16>,
    stamp: u64,
    t: u32,
    always: bool,
    visible: bool,
    k: f32,
    mem_dc: HDC,
    dib: HBITMAP,
    bits: *mut u32,
    bw: i32,
    bh: i32,
    font: HFONT,
    own_pid: u32,
    cache: Vec<(u32, bool)>,
}

thread_local! {
    /// Where inside the window the mouse took hold, while it is being dragged.
    static DRAG: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app unless it is already borrowed (a re-entrant message).
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            if let Some(app) = slot.as_mut() {
                f(app);
            }
        }
    });
}

// ---- state file -----------------------------------------------------------

fn json_string(rest: &str) -> String {
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let mut code = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
                    if (0xD800..0xDC00).contains(&code) {
                        let rest2: String = chars.clone().take(6).collect();
                        if let Some(lo) = rest2.strip_prefix("\\u") {
                            if let Ok(lo) = u32::from_str_radix(lo, 16) {
                                code = 0x10000 + ((code - 0xD800) << 10) + (lo - 0xDC00);
                                chars.by_ref().take(6).for_each(drop);
                            }
                        }
                    }
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                Some(other) => out.push(other),
                None => break,
            },
            _ => out.push(c),
        }
    }
    out
}

/// The raw value of `key` in a flat JSON object: a string unescaped, else the token.
fn field(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":");
    let at = json.find(&pat)? + pat.len();
    let rest = json[at..].trim_start();
    if let Some(s) = rest.strip_prefix('"') {
        Some(json_string(s))
    } else {
        let end = rest.find([',', '}']).unwrap_or(rest.len());
        Some(rest[..end].trim().to_string())
    }
}

fn write_time(path: &[u16]) -> u64 {
    unsafe {
        let mut data: WIN32_FILE_ATTRIBUTE_DATA = zeroed();
        if GetFileAttributesExW(path.as_ptr(), GetFileExInfoStandard, &mut data as *mut _ as *mut c_void) == 0 {
            return 0;
        }
        ((data.ftLastWriteTime.dwHighDateTime as u64) << 32) | data.ftLastWriteTime.dwLowDateTime as u64
    }
}

impl App {
    fn reload(&mut self) {
        let stamp = write_time(&self.state_path);
        if stamp == self.stamp {
            return;
        }
        self.stamp = stamp;
        let path = String::from_utf16_lossy(&self.state_path[..self.state_path.len() - 1]);
        let Ok(bytes) = std::fs::read(path) else { return };
        let json = String::from_utf8_lossy(&bytes);
        self.mood = Mood::parse(&field(&json, "mood").unwrap_or_default());
        self.sleepy = field(&json, "sleepy").as_deref() == Some("true");
        let line = field(&json, "line").unwrap_or_else(|| "Acá estoy".into());
        let detail = field(&json, "detail").unwrap_or_default();
        let text = if detail.is_empty() { line } else { format!("{line}\n{detail}") };
        self.text = text.encode_utf16().collect();
    }

    /// The session's name, read from the file Claude keeps for it. Looks again
    /// for the file only when the last one is gone.
    fn refresh_name(&mut self) {
        if self.id.is_empty() {
            return;
        }
        let needle = format!("\"sessionId\":\"{}\"", self.id);
        let read = |p: &std::path::Path| -> Option<String> {
            let text = std::fs::read_to_string(p).ok()?;
            if !text.contains(&needle) {
                return None;
            }
            field(&text, "name")
        };
        let mut found = self.name_file.as_deref().and_then(read);
        if found.is_none() {
            self.name_file = None;
            if let Ok(dir) = std::fs::read_dir(&self.sessions_dir) {
                for entry in dir.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("json") {
                        continue;
                    }
                    if let Some(n) = read(&path) {
                        self.name_file = Some(path);
                        found = Some(n);
                        break;
                    }
                }
            }
        }
        self.name = found.unwrap_or_default().encode_utf16().collect();
    }

    // ---- drawing ----------------------------------------------------------

    fn px(&self, v: f32) -> i32 {
        (v * self.k).round() as i32
    }

    fn ensure_dib(&mut self, w: i32, h: i32) {
        if w == self.bw && h == self.bh && !self.dib.is_null() {
            return;
        }
        unsafe {
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits: *mut c_void = null_mut();
            let dib = CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dib.is_null() {
                return;
            }
            SelectObject(self.mem_dc, dib as HGDIOBJ);
            if !self.dib.is_null() {
                DeleteObject(self.dib as HGDIOBJ);
            }
            self.dib = dib;
            self.bits = bits as *mut u32;
            self.bw = w;
            self.bh = h;
        }
    }

    fn render(&mut self) {
        let s = self.px(6.0).max(1);
        let (sw, sh) = (W as i32 * s, H as i32 * s);
        let (pad_x, pad_y, gap, radius) = (self.px(10.0), self.px(4.0), self.px(4.0), self.px(8.0));

        unsafe {
            SelectObject(self.mem_dc, self.font as HGDIOBJ);
            let mut r = RECT { left: 0, top: 0, right: self.px(200.0), bottom: 0 };
            let flags = DT_CENTER | DT_WORDBREAK | DT_NOPREFIX;
            DrawTextW(self.mem_dc, self.text.as_ptr(), self.text.len() as i32, &mut r, flags | DT_CALCRECT);
            let (tw, th) = (r.right, r.bottom);
            let (bub_w, bub_h) = (tw + 2 * pad_x, th + 2 * pad_y);

            // The session's name sits above Clawd, on one line.
            let nflags = DT_CENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
            let mut nr = RECT { left: 0, top: 0, right: self.px(170.0), bottom: 0 };
            let named = !self.name.is_empty();
            if named {
                DrawTextW(self.mem_dc, self.name.as_ptr(), self.name.len() as i32, &mut nr, nflags | DT_CALCRECT);
            }
            let (nw, nh) = if named { (nr.right.min(self.px(170.0)), nr.bottom) } else { (0, 0) };
            let (lab_w, lab_h) = if named { (nw + 2 * pad_x, nh + 2 * pad_y) } else { (0, 0) };
            let top = if named { lab_h + gap } else { 0 };

            let w = sw.max(bub_w).max(lab_w) + 2;
            let h = top + sh + gap + bub_h;
            self.ensure_dib(w, h);
            if self.bits.is_null() {
                return;
            }
            let buf = std::slice::from_raw_parts_mut(self.bits, (w * h) as usize);
            buf.fill(0);

            let ox = (w - sw) / 2;
            let grid = sprite::frame(self.mood, self.t, self.sleepy);
            for (y, row) in grid.iter().enumerate() {
                for (x, &c) in row.iter().enumerate() {
                    let Some(rgb) = sprite::color(c) else { continue };
                    let argb = 0xFF00_0000 | rgb;
                    for j in 0..s {
                        let base = ((top + y as i32 * s + j) * w + ox + x as i32 * s) as usize;
                        buf[base..base + s as usize].fill(argb);
                    }
                }
            }

            let (bx, by) = ((w - bub_w) / 2, top + sh + gap);
            let (lx, ly) = ((w - lab_w) / 2, 0);
            pill(buf, w, bx, by, bub_w, bub_h, radius, Some(BUBBLE));
            if named {
                pill(buf, w, lx, ly, lab_w, lab_h, radius, Some(LABEL));
            }
            SetBkMode(self.mem_dc, TRANSPARENT as _);
            SetTextColor(self.mem_dc, 0x00FF_FFFF);
            let mut tr = RECT { left: bx + pad_x, top: by + pad_y, right: bx + pad_x + tw, bottom: by + pad_y + th };
            DrawTextW(self.mem_dc, self.text.as_ptr(), self.text.len() as i32, &mut tr, flags);
            if named {
                SetTextColor(self.mem_dc, 0x001C_1E20);
                let mut lr = RECT { left: lx + pad_x, top: ly + pad_y, right: lx + pad_x + nw, bottom: ly + pad_y + nh };
                DrawTextW(self.mem_dc, self.name.as_ptr(), self.name.len() as i32, &mut lr, nflags);
            }
            GdiFlush();
            // GDI leaves alpha at 0 where it drew: the pills are opaque.
            pill(buf, w, bx, by, bub_w, bub_h, radius, None);
            if named {
                pill(buf, w, lx, ly, lab_w, lab_h, radius, None);
            }

            let mut cur: RECT = zeroed();
            GetWindowRect(self.hwnd, &mut cur);
            let pos = POINT { x: (cur.left + cur.right) / 2 - w / 2, y: cur.top };
            let size = SIZE { cx: w, cy: h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(self.hwnd, null_mut(), &pos, &size, self.mem_dc, &src, 0, &blend, ULW_ALPHA);
        }
    }

    // ---- visibility -------------------------------------------------------

    /// Some(true) for a Claude app window, None for our own (ignore it).
    fn is_claude(&mut self, hwnd: HWND) -> Option<bool> {
        if hwnd.is_null() {
            return Some(false);
        }
        unsafe {
            if IsIconic(hwnd) != 0 {
                return Some(false);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == self.own_pid {
                return None;
            }
            if let Some(&(_, yes)) = self.cache.iter().find(|(p, _)| *p == pid) {
                return Some(yes);
            }
            let mut yes = false;
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !process.is_null() {
                let mut buf = [0u16; 512];
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0 {
                    let name = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
                    yes = name.ends_with("\\claude.exe");
                }
                CloseHandle(process);
            }
            if self.cache.len() > 64 {
                self.cache.clear();
            }
            self.cache.push((pid, yes));
            Some(yes)
        }
    }

    fn refresh_visibility(&mut self) {
        let fg = unsafe { GetForegroundWindow() };
        let Some(claude) = self.is_claude(fg) else { return };
        self.set_visible(self.always || !claude);
    }

    fn set_visible(&mut self, show: bool) {
        if show == self.visible {
            return;
        }
        self.visible = show;
        unsafe {
            if show {
                self.refresh_name();
                self.reload();
                self.render();
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                SetTimer(self.hwnd, 1, TICK_MS, None);
            } else {
                KillTimer(self.hwnd, 1);
                ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }

    fn save_pos(&self) {
        unsafe {
            let mut r: RECT = zeroed();
            GetWindowRect(self.hwnd, &mut r);
            let _ = std::fs::write(&self.pos_path, format!("{} {}", (r.left + r.right) / 2, r.top));
        }
    }
}

// ---- window -----------------------------------------------------------------

/// A rounded rectangle. With a color it paints it; without, it only makes
/// what is already there opaque.
fn pill(buf: &mut [u32], w: i32, x0: i32, y0: i32, pw: i32, ph: i32, radius: i32, color: Option<u32>) {
    for y in 0..ph {
        let cy = if y < radius { radius - y } else if y >= ph - radius { y - (ph - radius - 1) } else { 0 };
        for x in 0..pw {
            let cx = if x < radius { radius - x } else if x >= pw - radius { x - (pw - radius - 1) } else { 0 };
            if cx * cx + cy * cy > radius * radius {
                continue;
            }
            let at = ((y0 + y) * w + x0 + x) as usize;
            match color {
                Some(c) => buf[at] = c,
                None => buf[at] |= 0xFF00_0000,
            }
        }
    }
}

/// Moves a window origin so that at least `keep` pixels of it stay inside the
/// desktop (all monitors): Clawd can go off the edge, never out of reach.
fn keep_reachable(left: i32, top: i32, w: i32, h: i32, keep: i32) -> (i32, i32) {
    let (vx, vy, vw, vh) = unsafe {
        (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN),
         GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))
    };
    let (keep_x, keep_y) = (keep.min(w), keep.min(h));
    (left.clamp(vx + keep_x - w, vx + vw - keep_x), top.clamp(vy + keep_y - h, vy + vh - keep_y))
}

/// Drags by hand, without Windows' own move loop, which stops a window at
/// the screen edges.
fn drag_to(hwnd: HWND, client_x: i32, client_y: i32) {
    let Some((ox, oy)) = DRAG.with(|d| d.get()) else { return };
    let mut keep = 0;
    with_app(|app| keep = app.px(50.0));
    unsafe {
        let mut r: RECT = zeroed();
        GetWindowRect(hwnd, &mut r);
        let (x, y) = keep_reachable(r.left + client_x - ox, r.top + client_y - oy, r.right - r.left, r.bottom - r.top, keep);
        SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn show_menu(hwnd: HWND) {
    let mut always = false;
    with_app(|app| always = app.always);
    unsafe {
        let menu = CreatePopupMenu();
        let checked = if always { MF_CHECKED } else { MF_UNCHECKED };
        AppendMenuW(menu, MF_STRING | checked, MENU_ALWAYS, wide("Mostrar siempre").as_ptr());
        AppendMenuW(menu, MF_STRING, MENU_CLOSE, wide("Cerrar Clawd").as_ptr());
        let mut pt: POINT = zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null()) as usize;
        DestroyMenu(menu);
        match cmd {
            MENU_ALWAYS => with_app(|app| {
                app.always = !app.always;
                if app.always {
                    app.set_visible(true);
                }
            }),
            MENU_CLOSE => {
                DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // The whole window is a handle: dragged by hand, see `drag_to`.
        WM_LBUTTONDOWN => {
            DRAG.with(|d| d.set(Some((lp as i16 as i32, (lp >> 16) as i16 as i32))));
            SetCapture(hwnd);
            0
        }
        WM_MOUSEMOVE => {
            if wp & 1 != 0 {
                drag_to(hwnd, lp as i16 as i32, (lp >> 16) as i16 as i32);
            }
            0
        }
        WM_LBUTTONUP => {
            if DRAG.with(|d| d.take()).is_some() {
                ReleaseCapture();
                with_app(|app| app.save_pos());
            }
            0
        }
        WM_CAPTURECHANGED => {
            DRAG.with(|d| d.set(None));
            0
        }
        WM_TIMER => {
            with_app(|app| {
                app.t = app.t.wrapping_add(1);
                if app.t % NAME_EVERY == 0 {
                    app.refresh_name();
                }
                app.reload();
                app.render();
            });
            0
        }
        WM_RBUTTONUP => {
            show_menu(hwnd);
            0
        }
        WM_CONTEXTMENU | WM_RBUTTONDOWN => 0,
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn on_win_event(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    with_app(|app| app.refresh_visibility());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let state = args.first().filter(|a| !a.starts_with("--")).cloned().unwrap_or_else(|| "state.json".into());
    let id = args.iter().position(|a| a == "--id").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();
    let dir = std::path::Path::new(&state).parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let pos_name = if id.is_empty() { "pos.json".to_string() } else { format!("pos-{id}.json") };
    let pos_path = dir.join(pos_name).to_string_lossy().into_owned();
    let config = std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| std::path::Path::new(&h).join(".claude")))
        .unwrap_or_default();

    unsafe {
        // One window per session: the lock is the session's id.
        let test = args.iter().any(|a| a == "--test");
        let name = format!("Local\\ClawdMiniFloat{}-{id}", if test { "Test" } else { "" });
        CreateMutexW(null(), 1, wide(&name).as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let class = wide("ClawdFloat");
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let k = GetDpiForSystem() as f32 / 96.0;

        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        RegisterClassW(&wc);

        let mut work: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as *mut c_void, 0);
        // Each open Clawd starts a little further left, so they do not stack.
        let mut open = 0;
        let mut prev: HWND = null_mut();
        loop {
            prev = FindWindowExW(null_mut(), prev, class.as_ptr(), null());
            if prev.is_null() {
                break;
            }
            open += 1;
        }
        let (mut cx, mut top) = (work.right - ((130 + 200 * open) as f32 * k) as i32, work.bottom - (260.0 * k) as i32);
        if let Ok(saved) = std::fs::read_to_string(&pos_path) {
            let nums: Vec<i32> = saved.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            if let [x, y] = nums[..] {
                (cx, top) = (x, y);
            }
        }

        let (left, top) = keep_reachable(cx - 90, top, 180, 200, (50.0 * k) as i32);
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(ex, class.as_ptr(), wide("Clawd").as_ptr(), WS_POPUP, left, top, 180, 200,
            null_mut(), null_mut(), instance, null());
        if hwnd.is_null() {
            return;
        }

        let font = CreateFontW(-(13.0 * k).round() as i32, 0, 0, 0, FW_SEMIBOLD as i32, 0, 0, 0,
            DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32, FF_DONTCARE as u32, wide("Segoe UI").as_ptr());

        let app = App {
            hwnd,
            state_path: wide(&state),
            pos_path,
            id,
            sessions_dir: config.join("sessions"),
            name_file: None,
            name: Vec::new(),
            mood: Mood::Idle,
            sleepy: false,
            text: "Acá estoy".encode_utf16().collect(),
            stamp: 0,
            t: 0,
            always: args.iter().any(|a| a == "--always"),
            visible: false,
            k,
            mem_dc: CreateCompatibleDC(null_mut()),
            dib: null_mut(),
            bits: null_mut(),
            bw: 0,
            bh: 0,
            font,
            own_pid: GetCurrentProcessId(),
            cache: Vec::new(),
        };
        APP.with(|cell| *cell.borrow_mut() = Some(app));

        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(on_win_event), 0, 0,
            WINEVENT_OUTOFCONTEXT);
        SetWinEventHook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, null_mut(), Some(on_win_event), 0, 0,
            WINEVENT_OUTOFCONTEXT);
        with_app(|app| {
            if app.always {
                app.set_visible(true);
            } else {
                app.refresh_visibility();
            }
        });

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::field;

    #[test]
    fn reads_fields_with_escapes() {
        let json = r#"{"mood":"typing","sleepy":false,"line":"Tecleando…","detail":"Edit · a\"b\\c \ud83d\ude00"}"#;
        assert_eq!(field(json, "mood").unwrap(), "typing");
        assert_eq!(field(json, "sleepy").unwrap(), "false");
        assert_eq!(field(json, "line").unwrap(), "Tecleando…");
        assert_eq!(field(json, "detail").unwrap(), "Edit · a\"b\\c 😀");
        assert_eq!(field(json, "nope"), None);
    }
}
