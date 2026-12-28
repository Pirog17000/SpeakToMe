// Copyright (c) Michael Susha aka Pirog, 2026
//! Окно сообщений, значок в трее и его меню.
use super::hotkey;
use super::overlay::Overlay;
use crate::ui::{self, SPEECH, tr};
use crate::{Control, TAP};
use std::cell::RefCell;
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

const ID_SPEECH: usize = 1; // и следующие, по числу языков
const ID_RUSSIAN: usize = 5;
const ID_ENGLISH: usize = 6;
const ID_AUTOSTART: usize = 10;
const ID_EXIT: usize = 11;

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("SpeakToMe");

struct App {
    control: Control,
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

/// Окно программы, доступное из потока распознавания.
#[derive(Clone, Copy)]
pub struct Handle(pub usize);

pub fn run() -> Result<()> {
    unsafe {
        let _mutex = CreateMutexW(None, false, w!("SpeakToMe.SingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: NAME, ..Default::default() });
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), NAME, NAME, WINDOW_STYLE(0), 0, 0, 0, 0, None, None, Some(instance), None)?;
        let control = Control::new(Handle(hwnd.0 as usize), ui::load());
        let app = App { control, text: String::new(), overlay: None, taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")) };
        APP.set(Some(app));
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

impl Handle {
    /// Диктовка дописана, возможно с ошибкой.
    pub fn done(self, error: Option<String>) {
        self.post(WM_DONE, error);
    }

    /// Текст изменился.
    pub fn heard(self, text: String) {
        self.post(WM_HEARD, Some(text));
    }

    pub fn copy(self, text: &str, last: bool) -> bool {
        super::input::copy(self.hwnd(), text, last)
    }

    fn hwnd(self) -> HWND {
        HWND(self.0 as *mut _)
    }

    fn post(self, msg: u32, text: Option<String>) {
        let text = text.map_or(0, |t| Box::into_raw(Box::new(t)) as isize);
        let _ = unsafe { PostMessageW(Some(self.hwnd()), msg, WPARAM(0), LPARAM(text)) };
    }
}

pub fn fatal(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), NAME, MB_ICONERROR) };
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        hotkey::WM_HOLD => {
            hotkey::lift_ctrl(wparam.0);
            with(|a| {
                a.control.hold();
                a.set_text(String::new());
                if a.overlay.is_none() {
                    unsafe { SetTimer(Some(hwnd), FRAMES, TAP.as_millis() as u32, None) };
                }
            });
            icon(hwnd, NIM_MODIFY, true, None);
        }
        hotkey::WM_RELEASE => {
            with(|a| a.control.release(wparam.0 == 1));
        }
        hotkey::WM_REPLAY => hotkey::replay_tap(),
        WM_DONE => {
            let error = (lparam.0 != 0).then(|| unsafe { *Box::from_raw(lparam.0 as *mut String) });
            with(|a| {
                a.control.done();
                if !a.control.busy() {
                    let _ = unsafe { KillTimer(Some(hwnd), FRAMES) };
                    a.overlay = None;
                }
            });
            icon(hwnd, NIM_MODIFY, recording(), error.as_deref());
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
        WM_SETTINGCHANGE => icon(hwnd, NIM_MODIFY, recording(), None),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ if with(|a| a.taskbar_created) == Some(msg) => icon(hwnd, NIM_ADD, recording(), None),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

fn menu(hwnd: HWND) {
    let Some(speech) = with(|a| a.control.speech) else { return };
    let check = |on: bool| if on { MF_CHECKED } else { MF_UNCHECKED };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &HSTRING::from(ui::hint()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        submenu(menu, tr("Язык речи", "Speech language"), &ui::speech_names(), ID_SPEECH, speech);
        submenu(menu, tr("Язык интерфейса", "Interface language"), &["Русский", "English"], ID_RUSSIAN, ui::english() as usize);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING | check(autostart()), ID_AUTOSTART, &HSTRING::from(tr("Запускать с Windows", "Start with Windows")));
        let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, &HSTRING::from(tr("Выход", "Exit")));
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
            ID_RUSSIAN | ID_ENGLISH => {
                ui::set_english(id == ID_ENGLISH);
                save(hwnd, speech);
            }
            _ if (ID_SPEECH..ID_SPEECH + SPEECH.len()).contains(&id) => {
                with(|a| a.control.speech = id - ID_SPEECH);
                save(hwnd, id - ID_SPEECH);
            }
            _ => {}
        }
    }
}

/// Подменю с выбором одного из `names`; их команды идут подряд от `id`.
unsafe fn submenu(menu: HMENU, title: &str, names: &[&str], id: usize, chosen: usize) {
    unsafe {
        let Ok(sub) = CreatePopupMenu() else { return };
        for (i, name) in names.iter().enumerate() {
            let _ = AppendMenuW(sub, MF_STRING, id + i, &HSTRING::from(*name));
        }
        let _ = CheckMenuRadioItem(sub, id as u32, (id + names.len() - 1) as u32, (id + chosen) as u32, MF_BYCOMMAND.0);
        let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, &HSTRING::from(title));
    }
}

/// Сохраняет выбор и обновляет подсказку значка.
fn save(hwnd: HWND, speech: usize) {
    icon(hwnd, NIM_MODIFY, recording(), ui::save(speech).err());
}

fn recording() -> bool {
    with(|a| a.control.busy()) == Some(true)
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
    fill(&mut n.szTip, &format!("SpeakToMe. {}", ui::hint()));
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
