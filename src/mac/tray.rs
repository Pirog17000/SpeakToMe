// Copyright (c) Michael Susha aka Pirog, 2026
//! Значок в строке меню, его меню и плашка. Всё в главном потоке.
use super::overlay::Overlay;
use super::sys::{malloc_zone_pressure_relief, on_main};
use super::{audio, hotkey, input};
use crate::ui::{self, SPEECH, tr};
use crate::{Control, TAP};
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{class, define_class, msg_send, sel};
use objc2_foundation::{NSArray, NSString, ns_string};
use std::cell::RefCell;
use std::time::{Duration, Instant};

const ID_SPEECH: isize = 1; // и следующие, по числу языков
const ID_RUSSIAN: isize = 5;
const ID_ENGLISH: isize = 6;
const ID_AUTOSTART: isize = 10;
const ID_EXIT: isize = 11;

const FRAME: f64 = 1.0 / 60.0;
/// Сколько держится плашка с ошибкой.
const ERROR_TIME: Duration = Duration::from_secs(5);

struct App {
    control: Control,
    text: String, // услышанное в текущей диктовке
    overlay: Option<Overlay>,
    show_at: Instant,            // раньше плашку не показываем: это может быть короткое нажатие
    hide_at: Option<Instant>,    // плашка с ошибкой
    timer: Option<Retained<AnyObject>>,
    awake: Option<Retained<AnyObject>>, // запрет системе усыплять программу
    item: Retained<AnyObject>,
    target: Retained<Target>,
    ready: bool, // доступ к клавишам есть
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "SpeakToMeTarget"]
    struct Target;

    impl Target {
        #[unsafe(method(pick:))]
        fn pick(&self, sender: &AnyObject) {
            pick(unsafe { msg_send![sender, tag] });
        }

        #[unsafe(method(frame:))]
        fn frame(&self, _timer: &AnyObject) {
            hotkey::check_released();
            with(App::frame);
        }

        #[unsafe(method(access:))]
        fn access(&self, timer: &AnyObject) {
            if hotkey::trusted(false) && hotkey::install() {
                let _: () = unsafe { msg_send![timer, invalidate] };
                with(|a| {
                    a.ready = true;
                    a.menu();
                });
            }
        }
    }
);

/// Связь с интерфейсом из потока распознавания.
#[derive(Clone, Copy)]
pub struct Handle;

impl Handle {
    /// Диктовка дописана, возможно с ошибкой.
    pub fn done(self, error: Option<String>) {
        // модель уже выгружена, но сам macOS не спешит забирать её память
        unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
        on_main(move || {
            with(|a| a.done(error));
        });
    }

    /// Текст изменился.
    pub fn heard(self, text: String) {
        on_main(move || {
            with(|a| a.set_text(text));
        });
    }

    pub fn copy(self, text: &str, last: bool) -> bool {
        input::copy(text, last)
    }
}

pub fn hold() {
    with(|a| {
        a.control.hold();
        if a.hide_at.take().is_some() {
            a.overlay = None;
        }
        a.set_text(String::new());
        a.show_at = Instant::now() + TAP;
        if a.awake.is_none() {
            a.awake = Some(unsafe {
                let info: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
                msg_send![&*info, beginActivityWithOptions: 0x00EF_FFFFu64, reason: ns_string!("dictation")]
            });
        }
        a.start_frames();
        a.icon();
    });
}

pub fn release(tap: bool) {
    with(|a| a.control.release(tap));
}

pub fn run() {
    autoreleasepool(|_| unsafe {
        let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![&*app, setActivationPolicy: 1isize]; // только строка меню
        let bar: Retained<AnyObject> = msg_send![class!(NSStatusBar), systemStatusBar];
        let item: Retained<AnyObject> = msg_send![&*bar, statusItemWithLength: -2.0f64];
        let target: Allocated<Target> = msg_send![<Target as objc2::ClassType>::class(), alloc];
        let target: Retained<Target> = msg_send![target, init];
        let speech = ui::load();
        let now = Instant::now();
        let a = App {
            control: Control::new(Handle, speech),
            text: String::new(),
            overlay: None,
            show_at: now,
            hide_at: None,
            timer: None,
            awake: None,
            item,
            target,
            ready: hotkey::trusted(true) && hotkey::install(),
        };
        if !a.ready {
            timer(&a.target, 1.0, sel!(access:));
        }
        a.icon();
        a.menu();
        APP.set(Some(a));
        audio::ask_permission();
        let _: () = msg_send![&*app, run];
    });
}

fn timer(target: &Target, every: f64, action: Sel) -> Retained<AnyObject> {
    unsafe {
        let none: Option<&AnyObject> = None;
        let t: Retained<AnyObject> = msg_send![class!(NSTimer), timerWithTimeInterval: every, target: target, selector: action, userInfo: none, repeats: true];
        let run_loop: Retained<AnyObject> = msg_send![class!(NSRunLoop), mainRunLoop];
        let _: () = msg_send![&*run_loop, addTimer: &*t, forMode: ns_string!("kCFRunLoopCommonModes")]; // и при открытом меню
        t
    }
}

impl App {
    fn set_text(&mut self, text: String) {
        if let Some(o) = &mut self.overlay {
            o.text(&text);
        }
        self.text = text;
    }

    fn start_frames(&mut self) {
        if self.timer.is_none() {
            self.timer = Some(timer(&self.target, FRAME, sel!(frame:)));
        }
    }

    fn stop_frames(&mut self) {
        self.overlay = None;
        self.hide_at = None;
        if let Some(t) = self.timer.take() {
            let _: () = unsafe { msg_send![&*t, invalidate] };
        }
    }

    fn frame(&mut self) {
        if self.hide_at.is_some_and(|t| t <= Instant::now()) {
            self.stop_frames();
        } else if let Some(o) = &mut self.overlay {
            o.frame();
        } else if self.show_at <= Instant::now() {
            self.overlay = Overlay::new(&self.text);
        }
    }

    fn done(&mut self, error: Option<String>) {
        self.control.done();
        if !self.control.busy() {
            if let Some(token) = self.awake.take() {
                unsafe {
                    let info: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
                    let _: () = msg_send![&*info, endActivity: &*token];
                }
            }
            match error {
                Some(e) => self.error(e),
                None => self.stop_frames(),
            }
        }
        self.icon();
    }

    /// Ошибка показывается в той же плашке.
    fn error(&mut self, text: String) {
        self.set_text(text);
        self.show_at = Instant::now();
        self.hide_at = Some(Instant::now() + ERROR_TIME);
        self.start_frames();
    }

    fn icon(&self) {
        unsafe {
            let busy = self.control.busy();
            let name = if busy { ns_string!("mic.fill") } else { ns_string!("mic") };
            let image: Option<Retained<AnyObject>> = msg_send![class!(NSImage), imageWithSystemSymbolName: name, accessibilityDescription: ns_string!("SpeakToMe")];
            // обычный значок красит сама система под строку меню, поэтому красный задаётся в самой картинке
            let image = image.map(|i| {
                if !busy {
                    return i;
                }
                let red: Retained<AnyObject> = msg_send![class!(NSColor), systemRedColor];
                let style: Retained<AnyObject> = msg_send![class!(NSImageSymbolConfiguration), configurationWithPaletteColors: &*NSArray::from_slice(&[&*red])];
                let painted: Option<Retained<AnyObject>> = msg_send![&*i, imageWithSymbolConfiguration: &*style];
                let painted = painted.unwrap_or(i);
                let _: () = msg_send![&*painted, setTemplate: false];
                painted
            });
            let button: Retained<AnyObject> = msg_send![&*self.item, button];
            let _: () = msg_send![&*button, setImage: image.as_deref()];
        }
    }

    fn menu(&self) {
        unsafe {
            let menu = new_menu();
            let hint = if self.ready { ui::hint() } else { tr("Разреши SpeakToMe в «Универсальном доступе»", "Allow SpeakToMe in Accessibility settings") };
            self.entry(&menu, hint, 0, false);
            separator(&menu);
            self.submenu(&menu, tr("Язык речи", "Speech language"), &ui::speech_names(), ID_SPEECH, self.control.speech);
            self.submenu(&menu, tr("Язык интерфейса", "Interface language"), &["Русский", "English"], ID_RUSSIAN, ui::english() as usize);
            separator(&menu);
            self.entry(&menu, tr("Запускать при входе", "Start at login"), ID_AUTOSTART, autostart());
            self.entry(&menu, tr("Выход", "Quit"), ID_EXIT, false);
            let _: () = msg_send![&*self.item, setMenu: &*menu];
        }
    }

    /// Пункт меню; с `id` 0 неактивный.
    unsafe fn entry(&self, menu: &AnyObject, title: &str, id: isize, checked: bool) -> Retained<AnyObject> {
        unsafe {
            let action = (id != 0).then_some(sel!(pick:));
            let entry: Retained<AnyObject> = msg_send![menu, addItemWithTitle: &*NSString::from_str(title), action: action, keyEquivalent: ns_string!("")];
            let _: () = msg_send![&*entry, setTarget: &*self.target];
            let _: () = msg_send![&*entry, setTag: id];
            let _: () = msg_send![&*entry, setState: checked as isize];
            let _: () = msg_send![&*entry, setEnabled: id != 0];
            entry
        }
    }

    /// Подменю с выбором одного из `names`; их номера идут подряд от `id`.
    unsafe fn submenu(&self, menu: &AnyObject, title: &str, names: &[&str], id: isize, chosen: usize) {
        unsafe {
            let sub = new_menu();
            for (i, name) in names.iter().enumerate() {
                self.entry(&sub, name, id + i as isize, i == chosen);
            }
            let entry = self.entry(menu, title, 0, false);
            let _: () = msg_send![&*entry, setEnabled: true];
            let _: () = msg_send![&*entry, setSubmenu: &*sub];
        }
    }
}

fn new_menu() -> Retained<AnyObject> {
    unsafe {
        let menu: Retained<AnyObject> = msg_send![class!(NSMenu), new];
        let _: () = msg_send![&*menu, setAutoenablesItems: false];
        menu
    }
}

fn separator(menu: &AnyObject) {
    unsafe {
        let line: Retained<AnyObject> = msg_send![class!(NSMenuItem), separatorItem];
        let _: () = msg_send![menu, addItem: &*line];
    }
}

fn pick(id: isize) {
    with(|a| {
        let speech = id - ID_SPEECH;
        let result = match id {
            ID_AUTOSTART => set_autostart(!autostart()),
            ID_EXIT => std::process::exit(0),
            ID_RUSSIAN | ID_ENGLISH => {
                ui::set_english(id == ID_ENGLISH);
                ui::save(a.control.speech).map_err(String::from)
            }
            _ if (0..SPEECH.len() as isize).contains(&speech) => {
                a.control.speech = speech as usize;
                ui::save(speech as usize).map_err(String::from)
            }
            _ => Ok(()),
        };
        a.menu();
        if let (Err(e), false) = (result, a.control.busy()) {
            a.error(e);
        }
    });
}

fn login_item() -> Retained<AnyObject> {
    unsafe { msg_send![class!(SMAppService), mainAppService] }
}

fn autostart() -> bool {
    let status: isize = unsafe { msg_send![&*login_item(), status] };
    status == 1
}

fn set_autostart(on: bool) -> Result<(), String> {
    let service = login_item();
    let result: Result<(), Retained<objc2_foundation::NSError>> =
        unsafe { if on { msg_send![&*service, registerAndReturnError: _] } else { msg_send![&*service, unregisterAndReturnError: _] } };
    result.map_err(|e| e.localizedDescription().to_string())
}
