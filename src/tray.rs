// Copyright (c) Michael Susha aka Pirog, 2026
//! Окно сообщений, значок в трее и его меню.
use crate::overlay::Overlay;
use crate::{CANCEL, FINISH, Job, RUN, hotkey};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::Sender;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

const WM_TRAY: u32 = WM_APP + 4;
const WM_DONE: u32 = WM_APP + 5;
const WM_HEARD: u32 = WM_APP + 6;

/// Таймер плашки: первый раз срабатывает, когда ясно, что это не короткое нажатие, дальше по кадрам.
const FRAMES: usize = 1;
const FRAME_MS: u32 = 16;

const LANGS: [(&str, &str); 3] = [("auto", "Русский / English"), ("ru", "Русский"), ("en", "English")];
const ID_LANG: usize = 1; // и следующие, по числу языков
const ID_AUTOSTART: usize = 10;
const ID_EXIT: usize = 11;

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("SpeakToMe");

struct App {
    jobs: Sender<Job>,
    current: Option<Arc<AtomicU8>>,
    busy: usize, // диктовки, которые ещё не дописаны
    lang: usize,
    text: String, // услышанное в текущей диктовке
    overlay: Option<Overlay>,
    taskbar_created: u32,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

impl App {
    fn set_text(&mut self, text: String) {
        if let Some(o) = &mut self.overlay {
            o.text(&text);
        }
        self.text = text;
    }
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    // Windows может прислать системное сообщение, пока мы обрабатываем своё: такому вложенному состояние не нужно
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn run(jobs: Sender<Job>, start: impl FnOnce(HWND)) -> Result<()> {
    unsafe {
        let _mutex = CreateMutexW(None, false, w!("SpeakToMe.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: NAME, ..Default::default() });
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), NAME, NAME, WINDOW_STYLE(0), 0, 0, 0, 0, None, None, Some(instance), None)?;
        let app = App { jobs, current: None, busy: 0, lang: load_lang(), text: String::new(), overlay: None, taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")) };
        APP.set(Some(app));
        start(hwnd);
        hotkey::install(hwnd)?;
        icon(hwnd, NIM_ADD, false, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
        icon(hwnd, NIM_DELETE, false, None);
    }
    Ok(())
}

/// Из потока распознавания: диктовка дописана, возможно с ошибкой.
pub fn done(hwnd: HWND, error: Option<String>) {
    let error = error.map_or(0, |e| Box::into_raw(Box::new(e)) as isize);
    let _ = unsafe { PostMessageW(Some(hwnd), WM_DONE, WPARAM(0), LPARAM(error)) };
}

/// Из потока распознавания: текст изменился.
pub fn heard(hwnd: HWND, text: String) {
    let _ = unsafe { PostMessageW(Some(hwnd), WM_HEARD, WPARAM(0), LPARAM(Box::into_raw(Box::new(text)) as isize)) };
}

pub fn fatal(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), NAME, MB_ICONERROR) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        hotkey::WM_HOLD => {
            hotkey::lift_ctrl(wparam.0);
            with(|a| {
                let state = Arc::new(AtomicU8::new(RUN));
                let _ = a.jobs.send(Job { lang: (a.lang > 0).then_some(LANGS[a.lang].0), state: state.clone() });
                a.current = Some(state);
                a.busy += 1;
                a.set_text(String::new());
                if a.overlay.is_none() {
                    unsafe { SetTimer(Some(hwnd), FRAMES, hotkey::TAP.as_millis() as u32, None) };
                }
            });
            icon(hwnd, NIM_MODIFY, true, None);
        }
        hotkey::WM_RELEASE => {
            if let Some(state) = with(|a| a.current.take()).flatten() {
                state.store(if wparam.0 == 1 { CANCEL } else { FINISH }, Ordering::Relaxed);
            }
        }
        hotkey::WM_REPLAY => hotkey::replay_tap(),
        WM_DONE => {
            let error = (lparam.0 != 0).then(|| unsafe { *Box::from_raw(lparam.0 as *mut String) });
            let busy = with(|a| {
                a.busy -= 1;
                if a.busy == 0 {
                    let _ = unsafe { KillTimer(Some(hwnd), FRAMES) };
                    a.overlay = None;
                }
                a.busy > 0
            });
            icon(hwnd, NIM_MODIFY, busy == Some(true), error.as_deref());
        }
        WM_HEARD => {
            let text = unsafe { *Box::from_raw(lparam.0 as *mut String) };
            with(|a| a.set_text(text));
        }
        WM_TIMER => {
            with(|a| match &mut a.overlay {
                Some(o) => o.frame(),
                None => {
                    a.overlay = Overlay::new(&a.text).ok();
                    unsafe { SetTimer(Some(hwnd), FRAMES, FRAME_MS, None) };
                }
            });
        }
        WM_TRAY if matches!(lparam.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) => menu(hwnd),
        WM_SETTINGCHANGE => icon(hwnd, NIM_MODIFY, with(|a| a.busy > 0) == Some(true), None),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ if with(|a| a.taskbar_created) == Some(msg) => icon(hwnd, NIM_ADD, false, None),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

fn menu(hwnd: HWND) {
    let Some(lang) = with(|a| a.lang) else { return };
    let check = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (i, (_, name)) in LANGS.iter().enumerate() {
            let _ = AppendMenuW(menu, MF_STRING, ID_LANG + i, &HSTRING::from(*name));
        }
        let _ = CheckMenuRadioItem(menu, ID_LANG as u32, (ID_LANG + LANGS.len() - 1) as u32, (ID_LANG + lang) as u32, MF_BYCOMMAND.0);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING | check(autostart()), ID_AUTOSTART, w!("Запускать с Windows"));
        let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, w!("Выход"));
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let _ = SetForegroundWindow(hwnd); // иначе меню не закроется по клику мимо
        let id = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, None, hwnd, None).0 as usize;
        let _ = DestroyMenu(menu);
        match id {
            ID_AUTOSTART => set_autostart(!autostart()),
            ID_EXIT => {
                let _ = DestroyWindow(hwnd);
            }
            _ if id >= ID_LANG && id < ID_LANG + LANGS.len() => {
                with(|a| a.lang = id - ID_LANG);
                if std::fs::write(lang_file(), LANGS[id - ID_LANG].0).is_err() {
                    icon(hwnd, NIM_MODIFY, false, Some("Не удалось сохранить язык: папка программы недоступна для записи"));
                }
            }
            _ => {}
        }
    }
}

fn lang_file() -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_extension("lang")
}

fn load_lang() -> usize {
    let code = std::fs::read_to_string(lang_file()).unwrap_or_default();
    LANGS.iter().position(|l| l.0 == code.trim()).unwrap_or(0)
}

fn command() -> Vec<u16> {
    let exe = std::env::current_exe().unwrap_or_default();
    format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect()
}

/// Включён ли автозапуск именно этого exe.
fn autostart() -> bool {
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, NAME, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    r.is_ok() && buf[..len as usize / 2] == command()[..]
}

fn set_autostart(on: bool) {
    let cmd = command();
    unsafe {
        let _ = if on {
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, NAME, REG_SZ.0, Some(cmd.as_ptr().cast()), size_of_val(&cmd[..]) as u32)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, NAME)
        };
    }
}

fn icon(hwnd: HWND, action: NOTIFY_ICON_MESSAGE, recording: bool, error: Option<&str>) {
    let mut n = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
    fill(&mut n.szTip, "SpeakToMe: удерживай Ctrl+Space");
    if let Some(e) = error {
        n.uFlags |= NIF_INFO;
        n.dwInfoFlags = NIIF_WARNING;
        fill(&mut n.szInfoTitle, "SpeakToMe");
        fill(&mut n.szInfo, e);
    }
    unsafe {
        n.hIcon = glyph(recording).unwrap_or_default();
        let _ = Shell_NotifyIconW(action, &n);
        let _ = DestroyIcon(n.hIcon);
    }
}

fn fill(to: &mut [u16], text: &str) {
    let room = to.len() - 1;
    for (t, u) in to[..room].iter_mut().zip(text.encode_utf16()) {
        *t = u;
    }
}

/// Микрофон из системного шрифта значков, под размер трея и тему панели задач; во время записи красный.
unsafe fn glyph(recording: bool) -> Result<HICON> {
    let mut light = 0u32;
    let mut len = 4;
    unsafe {
        let _ = RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("SystemUsesLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut light).cast()), Some(&mut len));
        let rgb = if recording { 0xFF3B30 } else if light != 0 { 0x000000 } else { 0xFFFFFF };
        let size = GetSystemMetrics(SM_CXSMICON);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let mask = CreateBitmap(size, size, 1, 1, None);
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Segoe MDL2 Assets"));
        let (old_bmp, old_font) = (SelectObject(dc, color.into()), SelectObject(dc, font.into()));
        SetTextColor(dc, COLORREF(0xFFFFFF));
        SetBkMode(dc, TRANSPARENT);
        let mut area = RECT { left: 0, top: 0, right: size, bottom: size };
        DrawTextW(dc, &mut [0xE720], &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        let _ = GdiFlush();
        // белым по чёрному: яркость и есть прозрачность
        for px in std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize) {
            *px = (*px & 0xFF) << 24 | rgb;
        }
        SelectObject(dc, old_bmp);
        SelectObject(dc, old_font);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() });
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        let _ = DeleteDC(dc);
        icon
    }
}
