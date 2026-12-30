use super::*;
use crate::i18n::tr;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const TRAY: u32 = WM_APP + 130;
const HIDE_ON_START: u32 = TRAY + 1;
const TRAY_TIMER: usize = 0x4553;
const TOGGLE: i32 = 0x4551;
const SHOW: i32 = 0x4552;
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "EROID VPN";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn autostart(enabled: bool) -> Result<(), String> {
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(KEY).map_err(|e| e.to_string())?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_value(NAME, &format!("\"{}\" --tray", exe.display()))
            .map_err(|e| e.to_string())
    } else {
        match key.delete_value(NAME) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

struct State {
    ctx: egui::Context,
    tray: Cell<bool>,
    minimize: Cell<bool>,
    running: Cell<bool>,
    blocked: Cell<bool>,
    pending: Cell<bool>,
    taskbar: u32,
    meter: Cell<Option<meter::Rates>>,
    mini: Cell<bool>,
    point: Cell<egui::Pos2>,
}

fn notify(
    hwnd: HWND,
    operation: u32,
    running: bool,
    blocked: bool,
    rates: Option<meter::Rates>,
) -> bool {
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of_val(&data) as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = TRAY;
        let speed = rates.map(meter::tip);
        let tip = wide(if let Some(ref s) = speed {
            s
        } else if blocked {
            tr("EROID VPN · Трафик заблокирован")
        } else if running {
            tr("EROID VPN · Подключено")
        } else {
            tr("EROID VPN · Отключено")
        });
        data.szTip[..tip.len()].copy_from_slice(&tip);
        let mut pixels = [0u8; 32 * 32 * 4];
        for y in 0..32i32 {
            for x in 0..32i32 {
                let i = ((31 - y) * 32 + x) as usize * 4;
                if (x - 16).pow(2) + (y - 16).pow(2) > 240 {
                    continue;
                }
                let bar = (6..=25).contains(&(x + (y % 7) / 2))
                    && (6..=24).contains(&y)
                    && (y - 6) % 7 < 4;
                let color = if !bar {
                    [32, 23, 19, 255]
                } else if running {
                    [165, 227, 84, 255]
                } else if (13..17).contains(&y) {
                    [231, 216, 72, 255]
                } else {
                    [251, 249, 248, 255]
                };
                pixels[i..i + 4].copy_from_slice(&color);
            }
        }
        if let Some(r) = rates {
            meter::paint(&mut pixels, r);
        }
        if operation != NIM_DELETE {
            data.hIcon = CreateIcon(
                null_mut(),
                32,
                32,
                1,
                32,
                [0u8; 128].as_ptr(),
                pixels.as_ptr(),
            );
        }
        let result = Shell_NotifyIconW(operation, &data) != 0;
        if !data.hIcon.is_null() {
            DestroyIcon(data.hIcon);
        }
        result
    }
}

fn set_keys(hwnd: HWND, enabled: bool) -> bool {
    unsafe {
        UnregisterHotKey(hwnd, TOGGLE);
        UnregisterHotKey(hwnd, SHOW);
        if !enabled {
            return true;
        }
        let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
        if RegisterHotKey(hwnd, TOGGLE, mods, VK_F9 as u32) == 0 {
            return false;
        }
        if RegisterHotKey(hwnd, SHOW, mods, VK_F10 as u32) == 0 {
            UnregisterHotKey(hwnd, TOGGLE);
            return false;
        }
        true
    }
}
fn restore(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
}

unsafe fn menu(hwnd: HWND, running: bool, blocked: bool) -> u32 {
    let popup = CreatePopupMenu();
    if popup.is_null() {
        return 0;
    }
    AppendMenuW(popup, MF_STRING, 1, wide(tr("Открыть EROID VPN")).as_ptr());
    AppendMenuW(
        popup,
        MF_STRING,
        2,
        wide(if blocked {
            tr("Снять блокировку")
        } else if running {
            tr("Отключить")
        } else {
            tr("Подключить")
        })
        .as_ptr(),
    );
    AppendMenuW(popup, MF_SEPARATOR, 0, null());
    AppendMenuW(popup, MF_STRING, 3, wide(tr("Выйти")).as_ptr());
    let mut p: POINT = std::mem::zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let action = TrackPopupMenu(
        popup,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(popup);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    action as u32
}

// This subclass and the eframe event loop live on the same UI thread.
// Each invocation keeps the state alive even if a nested menu destroys the window.
unsafe extern "system" fn messages(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let ptr = data as *const State;
    Rc::increment_strong_count(ptr);
    let state = Rc::from_raw(ptr);
    if msg == WM_NCDESTROY {
        KillTimer(hwnd, TRAY_TIMER);
        set_keys(hwnd, false);
        notify(hwnd, NIM_DELETE, false, false, None);
        RemoveWindowSubclass(hwnd, Some(messages), id);
        drop(Rc::from_raw(ptr));
    } else if msg == HIDE_ON_START && state.tray.get() {
        ShowWindow(hwnd, SW_HIDE);
        return 0;
    } else if msg == WM_TIMER && w == TRAY_TIMER {
        if IsWindowVisible(hwnd) == 0 {
            // A hidden HWND doesn't get automatic redraws. Keep status and
            // subscription updates flowing even when the window is in the tray.
            PostMessageW(hwnd, WM_PAINT, 0, 0);
        }
        return 0;
    } else if msg == WM_CLOSE && IsWindowVisible(hwnd) == 0 {
        PostMessageW(hwnd, WM_PAINT, 0, 0);
    } else if msg == state.taskbar && msg != 0 {
        let ok = notify(
            hwnd,
            NIM_ADD,
            state.running.get(),
            state.blocked.get(),
            state.meter.get(),
        );
        state.tray.set(ok);
        if !ok {
            restore(hwnd);
        }
    } else if msg == WM_SYSCOMMAND
        && w & 0xfff0 == SC_MINIMIZE as usize
        && state.minimize.get()
        && state.tray.get()
    {
        ShowWindow(hwnd, SW_HIDE);
        return 0;
    } else if msg == TRAY || msg == WM_HOTKEY {
        let action = match (msg, w as i32, l as u32) {
            (TRAY, _, WM_LBUTTONUP) => {
                let mut pos: POINT = std::mem::zeroed();
                GetCursorPos(&mut pos);
                use windows_sys::Win32::Graphics::Gdi::{
                    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
                };
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                GetMonitorInfoW(MonitorFromPoint(pos, MONITOR_DEFAULTTONEAREST), &mut info);
                let r = info.rcWork;
                let scale = state.ctx.pixels_per_point();
                let x = (pos.x as f32 / scale - 160.)
                    .min(r.right as f32 / scale - 332.)
                    .max(r.left as f32 / scale + 12.);
                let y = (pos.y as f32 / scale - 256.)
                    .min(r.bottom as f32 / scale - 252.)
                    .max(r.top as f32 / scale + 12.);
                state.point.set(egui::pos2(x, y));
                state.mini.set(!state.mini.get());
                state.ctx.request_repaint();
                PostMessageW(hwnd, WM_PAINT, 0, 0);
                0
            }
            (TRAY, _, WM_LBUTTONDBLCLK) => 1,
            (TRAY, _, WM_RBUTTONUP) => menu(hwnd, state.running.get(), state.blocked.get()),
            (WM_HOTKEY, TOGGLE, _) => 2,
            (WM_HOTKEY, SHOW, _) => 1,
            _ => 0,
        };
        match action {
            1 => {
                state.mini.set(false);
                restore(hwnd)
            }
            2 => {
                state.pending.set(true);
                state.ctx.request_repaint();
                if IsWindowVisible(hwnd) == 0 {
                    PostMessageW(hwnd, WM_PAINT, 0, 0);
                }
            }
            3 => {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            _ => {}
        }
        return 0;
    }
    DefSubclassProc(hwnd, msg, w, l)
}

pub(super) struct Desktop {
    hwnd: usize,
    state: Rc<State>,
    launch: bool,
    hide_at_start: bool,
    original_icon: isize,
    speed_icon: isize,
    focused: bool,
    warning: Option<String>,
}

impl Desktop {
    pub fn remind(&self, message: &str) {
        if self.hwnd == 0 {
            return;
        }
        unsafe {
            let mut data: NOTIFYICONDATAW = std::mem::zeroed();
            data.cbSize = std::mem::size_of_val(&data) as u32;
            data.hWnd = self.hwnd as HWND;
            data.uID = 1;
            data.uFlags = NIF_INFO;
            for (dst, c) in data.szInfoTitle.iter_mut().zip("EROID VPN".encode_utf16()) {
                *dst = c;
            }
            for (dst, c) in data.szInfo.iter_mut().zip(message.encode_utf16().take(255)) {
                *dst = c;
            }
            Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }
    pub fn new(
        ctx: &egui::Context,
        cc: Option<&eframe::CreationContext<'_>>,
        settings: &AppSettings,
    ) -> Self {
        let handle = cc.and_then(|cc| cc.window_handle().ok().map(|h| h.as_raw()));
        let hwnd = match handle {
            Some(RawWindowHandle::Win32(h)) => h.hwnd.get() as HWND,
            _ => null_mut(),
        };
        let launch = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(KEY)
            .and_then(|k| k.get_value::<String, _>(NAME))
            .is_ok();
        let state = Rc::new(State {
            ctx: ctx.clone(),
            tray: Cell::new(false),
            minimize: Cell::new(settings.minimize_to_tray),
            running: Cell::new(false),
            blocked: Cell::new(false),
            pending: Cell::new(false),
            meter: Cell::new(None),
            mini: Cell::new(false),
            point: Cell::new(egui::Pos2::ZERO),
            taskbar: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
        });
        let mut warning = None;
        unsafe {
            let raw = Rc::into_raw(state.clone());
            if !hwnd.is_null()
                && SetWindowSubclass(hwnd, Some(messages), TRAY as usize, raw as usize) != 0
            {
                state.tray.set(notify(hwnd, NIM_ADD, false, false, None));
                SetTimer(hwnd, TRAY_TIMER, 2000, None);
                if settings.hotkeys && !set_keys(hwnd, true) {
                    warning = Some(
                        tr("Сочетание клавиш занято. Отключите и включите горячие клавиши ещё раз.")
                            .into(),
                    );
                }
            } else {
                drop(Rc::from_raw(raw));
            }
        }
        Self {
            hwnd: hwnd as usize,
            state,
            launch,
            original_icon: 0,
            speed_icon: 0,
            focused: false,
            hide_at_start: std::env::args_os().any(|s| s == "--tray"),
            warning,
        }
    }
    pub fn refresh_language(&self) {
        if self.state.tray.get() {
            notify(
                self.hwnd as HWND,
                NIM_MODIFY,
                self.state.running.get(),
                self.state.blocked.get(),
                self.state.meter.get(),
            );
        }
    }
    pub fn sync_minimize(&self, enabled: bool) {
        self.state.minimize.set(enabled);
    }
    pub fn poll(&mut self, running: bool, blocked: bool, rates: Option<meter::Rates>) -> bool {
        let different = self.state.meter.replace(rates) != rates;
        if different && self.hwnd != 0 {
            self.update_icon(rates);
        }
        let changed = self.state.blocked.replace(blocked) != blocked;
        if (self.state.running.replace(running) != running || changed || different)
            && self.state.tray.get()
        {
            notify(self.hwnd as HWND, NIM_MODIFY, running, blocked, rates);
        }
        if self.hide_at_start {
            self.hide_at_start = false;
            if self.state.tray.get() {
                unsafe {
                    // eframe shows the window after painting its first frame.
                    PostMessageW(self.hwnd as HWND, HIDE_ON_START, 0, 0);
                }
            }
        }
        self.state.pending.replace(false)
    }
    pub fn hidden(&self) -> bool {
        self.hwnd != 0
            && unsafe {
                IsWindowVisible(self.hwnd as HWND) == 0 || IsIconic(self.hwnd as HWND) != 0
            }
    }
    pub fn show(&self) {
        restore(self.hwnd as HWND);
    }
    pub fn settings(
        &mut self,
        ui: &mut egui::Ui,
        c: &ThemeColors,
        settings: &mut AppSettings,
    ) -> bool {
        let mut save = false;
        panel(c,18.).show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.label(title(tr("Быстрый доступ"),16.));
            if !self.state.tray.get(){ui.colored_label(c.warning,tr("Значок в трее недоступен."));return;}
            let mut show=!settings.options.hide_meter;
            if ui.checkbox(&mut show,tr("Скорость на значке панели задач")).changed(){settings.options.hide_meter=!show;save=true;}
            ui.small(tr("TUN · сверху приём, снизу отправка. K — КиБ/с, M — МиБ/с. Точные значения видны при наведении в трее."));
            ui.small(tr("Щелчок по значку открывает мини-панель, правая кнопка — меню."));
            if ui.checkbox(&mut settings.minimize_to_tray,tr("При сворачивании скрывать окно в трей")).changed(){
                self.state.minimize.set(settings.minimize_to_tray);save=true;
            }
            if ui.checkbox(&mut self.launch,tr("Запускать в трее при входе в Windows")).changed(){
                if let Err(e)=autostart(self.launch){self.launch=!self.launch;self.warning=Some(e);}
            }
            ui.label(RichText::new(tr("При запуске Windows может запросить права администратора.")).size(13.).color(c.text_secondary));
            if ui.checkbox(&mut settings.hotkeys,tr("Глобальные горячие клавиши")).changed(){
                if set_keys(self.hwnd as HWND,settings.hotkeys){self.warning=None;}
                else{settings.hotkeys=false;self.warning=Some(tr("Сочетание уже используется другой программой.").into());}
                save=true;
            }
            ui.label(RichText::new(tr("Ctrl + Alt + F9    Включить или отключить VPN\nCtrl + Alt + F10   Показать окно")).color(c.text_secondary));
            if let Some(msg)=&self.warning{ui.colored_label(c.warning,msg);}
            if ui.button(tr("Свернуть в трей")).clicked(){unsafe{ShowWindow(self.hwnd as HWND,SW_HIDE);}}
        });
        save
    }
}

impl Desktop {
    fn update_icon(&mut self, rates: Option<meter::Rates>) {
        unsafe {
            let icon = if let Some(values) = rates {
                let mut pixels = [0u8; 32 * 32 * 4];
                meter::paint(&mut pixels, values);
                let icon = CreateIcon(
                    null_mut(),
                    32,
                    32,
                    1,
                    32,
                    [0u8; 128].as_ptr(),
                    pixels.as_ptr(),
                );
                if icon.is_null() {
                    return;
                }
                icon as isize
            } else {
                self.original_icon
            };
            let old = SendMessageW(self.hwnd as HWND, WM_SETICON, ICON_BIG as usize, icon);
            if self.speed_icon == 0 {
                self.original_icon = old;
            } else {
                DestroyIcon(self.speed_icon as _);
            }
            self.speed_icon = if rates.is_some() { icon } else { 0 };
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        if self.speed_icon != 0 {
            self.update_icon(None);
        }
    }
}
impl VpnApp {
    pub(super) fn mini_panel(&mut self, ctx: &egui::Context, running: bool) -> bool {
        let d = &mut self.desktop;
        if !d.state.mini.get() {
            d.focused = false;
            return false;
        }
        if self.advanced.locked {
            d.state.mini.set(false);
            d.show();
            return false;
        }
        let position = d.state.point.get();
        let was_focused = d.focused;
        let mut focused = was_focused;
        let mut hide = false;
        let mut toggle = false;
        let mut open = false;
        let c = self.colors();
        let blocked = self.runner.blocked();
        let active = if running {
            self.session.name.clone()
        } else {
            self.settings
                .nodes
                .get(self.settings.selected_idx.unwrap_or(0))
                .map(|n| display_name(&n.name))
                .unwrap_or_else(|| tr("Добавить подписку").into())
        };
        let rates = self.session.rates;
        let state = if blocked {
            tr("Блокировка")
        } else if running {
            tr("Подключено")
        } else {
            tr("Отключено")
        };
        let builder = egui::ViewportBuilder::default()
            .with_title(tr("EROID · Быстрый доступ"))
            .with_position(position)
            .with_inner_size([320., 240.])
            .with_decorations(false)
            .with_resizable(false)
            .with_active(true)
            .with_taskbar(false)
            .with_always_on_top();
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("eroid-mini"),
            builder,
            |mini, _| {
                mini.input(|i| {
                    hide = i.viewport().close_requested()
                        || i.key_pressed(egui::Key::Escape)
                        || (was_focused && !i.focused);
                    focused |= i.focused;
                });
                egui::CentralPanel::default()
                    .frame(
                        Frame::none()
                            .fill(c.bg)
                            .inner_margin(Margin::same(16.))
                            .stroke(Stroke::new(1.0_f32, c.border)),
                    )
                    .show(mini, |ui| {
                        if self.settings.theme == AppTheme::Glass {
                            crate::theme::aurora(ui.painter(), ui.max_rect().expand(16.), 0.2);
                        }
                        ui.horizontal(|ui| {
                            ui.label(title("eroid.", 20.));
                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(" × ").clicked() {
                                    hide = true;
                                }
                                ui.colored_label(
                                    if blocked {
                                        c.danger
                                    } else if running {
                                        c.accent
                                    } else {
                                        c.text_secondary
                                    },
                                    state,
                                );
                            });
                        });
                        ui.add_space(7.);
                        ui.add(egui::Label::new(title(active.clone(), 16.)).truncate());
                        ui.add_space(6.);
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                c.accent,
                                format!("↓  {}", home::speed(rates.map(|v| v.0))),
                            );
                            ui.separator();
                            ui.label(format!("↑  {}", home::speed(rates.map(|v| v.1))));
                        });
                        ui.add_space(11.);
                        let action = if blocked {
                            tr("Снять блокировку")
                        } else if running {
                            tr("Отключить")
                        } else {
                            tr("Подключить")
                        };
                        toggle = ui
                            .add_sized(
                                [ui.available_width(), 40.],
                                egui::Button::new(RichText::new(action).strong().color(c.bg))
                                    .fill(c.accent)
                                    .rounding(11.),
                            )
                            .clicked();
                        open = ui
                            .add_sized(
                                [ui.available_width(), 34.],
                                egui::Button::new(tr("Открыть EROID VPN")).rounding(11.),
                            )
                            .clicked();
                    });
            },
        );
        self.desktop.focused = focused;
        if hide || toggle || open {
            self.desktop.state.mini.set(false);
            self.desktop.focused = false;
        }
        if open {
            self.desktop.show();
        }
        toggle
    }
}
