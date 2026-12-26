use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};

use crossbeam_channel::Sender;
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_EXTENDED,
    MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_QUIT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

use crate::core::trigger::RawInputEvent;

use super::SELF_INJECT_TAG;

pub const HOOK_MODE_NORMAL: u8 = 0;
pub const HOOK_MODE_CAPTURE_KEY: u8 = 1;
pub const HOOK_MODE_PICK_POINT: u8 = 2;

struct HookGlobals {
    tx: Sender<RawInputEvent>,
    capture_mode: Arc<AtomicU8>,
    record_moves: Arc<AtomicBool>,
    need_lr_mouse: Arc<AtomicBool>,
    mod_lctrl: AtomicBool,
    mod_rctrl: AtomicBool,
    mod_lalt: AtomicBool,
    mod_ralt: AtomicBool,
    mod_lshift: AtomicBool,
    mod_rshift: AtomicBool,
    last_move_emit: AtomicU64,
}

static HOOK_GLOBALS: OnceLock<HookGlobals> = OnceLock::new();

pub struct GlobalHookThread {
    thread_id: Arc<AtomicU32>,
    capture_mode: Arc<AtomicU8>,
    record_moves: Arc<AtomicBool>,
    need_lr_mouse: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl GlobalHookThread {
    pub fn start(tx: Sender<RawInputEvent>) -> Result<Self, String> {
        let capture_mode = Arc::new(AtomicU8::new(HOOK_MODE_NORMAL));
        let record_moves = Arc::new(AtomicBool::new(false));
        let need_lr_mouse = Arc::new(AtomicBool::new(false));
        let thread_id = Arc::new(AtomicU32::new(0));

        if HOOK_GLOBALS
            .set(HookGlobals {
                tx,
                capture_mode: Arc::clone(&capture_mode),
                record_moves: Arc::clone(&record_moves),
                need_lr_mouse: Arc::clone(&need_lr_mouse),
                mod_lctrl: AtomicBool::new(false),
                mod_rctrl: AtomicBool::new(false),
                mod_lalt: AtomicBool::new(false),
                mod_ralt: AtomicBool::new(false),
                mod_lshift: AtomicBool::new(false),
                mod_rshift: AtomicBool::new(false),
                last_move_emit: AtomicU64::new(0),
            })
            .is_err()
        {
            return Err("global hooks are already initialized in this process".to_string());
        }

        let tid_clone = Arc::clone(&thread_id);
        let (ready_tx, ready_rx) = crossbeam_channel::bounded::<Result<(), String>>(1);

        let handle = thread::Builder::new()
            .name("cadence-ll-hooks".to_string())
            .spawn(move || unsafe {
                let mut init_msg = MSG::default();
                let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);
                tid_clone.store(GetCurrentThreadId(), Ordering::Release);

                let hmod: Option<HINSTANCE> = GetModuleHandleW(None).ok().map(Into::into);

                let kb_hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_hook_proc), hmod, 0) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("WH_KEYBOARD_LL failed: {}", e)));
                        return;
                    }
                };
                let mouse_hook = match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), hmod, 0)
                {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = UnhookWindowsHookEx(kb_hook);
                        let _ = ready_tx.send(Err(format!("WH_MOUSE_LL failed: {}", e)));
                        return;
                    }
                };

                let _ = ready_tx.send(Ok(()));

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let _ = UnhookWindowsHookEx(mouse_hook);
                let _ = UnhookWindowsHookEx(kb_hook);
            })
            .map_err(|e| format!("failed to spawn hook thread: {}", e))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                thread_id,
                capture_mode,
                record_moves,
                need_lr_mouse,
                handle: Some(handle),
            }),
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => {
                let _ = handle.join();
                Err("hook thread exited unexpectedly".to_string())
            }
        }
    }

    pub fn set_capture_mode(&self, mode: u8) {
        self.capture_mode.store(mode, Ordering::Release);
    }

    pub fn set_record_moves(&self, enabled: bool) {
        self.record_moves.store(enabled, Ordering::Release);
    }

    pub fn set_need_lr_mouse(&self, enabled: bool) {
        self.need_lr_mouse.store(enabled, Ordering::Release);
    }

    pub fn request_stop(&self) {
        let tid = self.thread_id.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn stop(&mut self) {
        self.request_stop();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for GlobalHookThread {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe extern "system" fn kb_hook_proc(n_code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    if n_code < 0 || l_param.0 == 0 {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }
    let Some(g) = HOOK_GLOBALS.get() else {
        return CallNextHookEx(None, n_code, w_param, l_param);
    };

    let kb = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
    // Filter ONLY Cadence's own synthetic inputs (SELF_INJECT_TAG).
    // Do NOT drop all LLKHF_INJECTED events so software remappers, virtual keyboards,
    // and remote tools work seamlessly with hotkeys and interactive key capture.
    if kb.dwExtraInfo == SELF_INJECT_TAG {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    let msg = w_param.0 as u32;
    let vk = kb.vkCode as u16;
    let extended = (kb.flags.0 & LLKHF_EXTENDED.0) != 0;
    let mode = g.capture_mode.load(Ordering::Acquire);
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

    // Track left/right modifier keys independently so releasing one side never clears the other.
    match vk {
        0xA2 => {
            g.mod_lctrl.store(is_down, Ordering::Relaxed);
        }
        0xA3 => {
            g.mod_rctrl.store(is_down, Ordering::Relaxed);
        }
        0x11 => {
            g.mod_lctrl.store(is_down, Ordering::Relaxed);
            if is_up {
                g.mod_rctrl.store(false, Ordering::Relaxed);
            }
        }
        0xA4 => {
            g.mod_lalt.store(is_down, Ordering::Relaxed);
        }
        0xA5 => {
            g.mod_ralt.store(is_down, Ordering::Relaxed);
        }
        0x12 => {
            g.mod_lalt.store(is_down, Ordering::Relaxed);
            if is_up {
                g.mod_ralt.store(false, Ordering::Relaxed);
            }
        }
        0xA0 => {
            g.mod_lshift.store(is_down, Ordering::Relaxed);
        }
        0xA1 => {
            g.mod_rshift.store(is_down, Ordering::Relaxed);
        }
        0x10 => {
            g.mod_lshift.store(is_down, Ordering::Relaxed);
            if is_up {
                g.mod_rshift.store(false, Ordering::Relaxed);
            }
        }
        _ => {}
    }

    if is_down {
        let ctrl = g.mod_lctrl.load(Ordering::Relaxed) || g.mod_rctrl.load(Ordering::Relaxed);
        let alt = g.mod_lalt.load(Ordering::Relaxed) || g.mod_ralt.load(Ordering::Relaxed);
        let shift = g.mod_lshift.load(Ordering::Relaxed) || g.mod_rshift.load(Ordering::Relaxed);
        let is_alt_f4 = vk == 0x73 && alt;
        if mode == HOOK_MODE_CAPTURE_KEY && is_alt_f4 {
            return CallNextHookEx(None, n_code, w_param, l_param);
        }
        let sent = g
            .tx
            .try_send(RawInputEvent::KeyDown {
                vk,
                extended,
                ctrl,
                alt,
                shift,
            })
            .is_ok();
        if mode == HOOK_MODE_CAPTURE_KEY
            && !matches!(vk, 0x10..=0x12 | 0xA0..=0xA5)
            && sent
        {
            return LRESULT(1);
        }
    } else if is_up {
        let _ = g.tx.try_send(RawInputEvent::KeyUp { vk, extended });
    }

    CallNextHookEx(None, n_code, w_param, l_param)
}

unsafe extern "system" fn mouse_hook_proc(n_code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    if n_code < 0 || l_param.0 == 0 {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }
    let Some(g) = HOOK_GLOBALS.get() else {
        return CallNextHookEx(None, n_code, w_param, l_param);
    };

    let ms = &*(l_param.0 as *const MSLLHOOKSTRUCT);
    if ms.dwExtraInfo == SELF_INJECT_TAG {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    let msg = w_param.0 as u32;
    let x = ms.pt.x;
    let y = ms.pt.y;
    let mode = g.capture_mode.load(Ordering::Acquire);

    match msg {
        WM_MOUSEMOVE => {
            let need_move = g.record_moves.load(Ordering::Relaxed) || mode == HOOK_MODE_PICK_POINT;
            if need_move {
                let ts = ms.time as u64;
                let prev = g.last_move_emit.load(Ordering::Relaxed);
                if ts.wrapping_sub(prev) >= 16 {
                    g.last_move_emit.store(ts, Ordering::Relaxed);
                    let _ = g.tx.try_send(RawInputEvent::MouseMove { x, y });
                }
            }
        }
        WM_LBUTTONDOWN => {
            if g.need_lr_mouse.load(Ordering::Relaxed) || mode == HOOK_MODE_PICK_POINT {
                let sent = g
                    .tx
                    .try_send(RawInputEvent::MouseDown {
                        button_vk: 0x01,
                        x,
                        y,
                    })
                    .is_ok();
                if mode == HOOK_MODE_PICK_POINT && sent {
                    return LRESULT(1);
                }
            }
        }
        WM_LBUTTONUP => {
            if g.need_lr_mouse.load(Ordering::Relaxed) || mode == HOOK_MODE_PICK_POINT {
                let _ = g.tx.try_send(RawInputEvent::MouseUp {
                    button_vk: 0x01,
                    x,
                    y,
                });
            }
        }
        WM_RBUTTONDOWN => {
            if g.need_lr_mouse.load(Ordering::Relaxed) {
                let _ = g.tx.try_send(RawInputEvent::MouseDown {
                    button_vk: 0x02,
                    x,
                    y,
                });
            }
        }
        WM_RBUTTONUP => {
            if g.need_lr_mouse.load(Ordering::Relaxed) {
                let _ = g.tx.try_send(RawInputEvent::MouseUp {
                    button_vk: 0x02,
                    x,
                    y,
                });
            }
        }
        WM_MBUTTONDOWN => {
            let sent = g
                .tx
                .try_send(RawInputEvent::MouseDown {
                    button_vk: 0x04,
                    x,
                    y,
                })
                .is_ok();
            if mode == HOOK_MODE_CAPTURE_KEY && sent {
                return LRESULT(1);
            }
        }
        WM_MBUTTONUP => {
            let _ = g.tx.try_send(RawInputEvent::MouseUp {
                button_vk: 0x04,
                x,
                y,
            });
        }
        WM_XBUTTONDOWN => {
            let xbtn = (ms.mouseData >> 16) as u16;
            let button_vk = if xbtn == 1 { 0x05 } else { 0x06 };
            let sent = g
                .tx
                .try_send(RawInputEvent::MouseDown { button_vk, x, y })
                .is_ok();
            if mode == HOOK_MODE_CAPTURE_KEY && sent {
                return LRESULT(1);
            }
        }
        WM_XBUTTONUP => {
            let xbtn = (ms.mouseData >> 16) as u16;
            let button_vk = if xbtn == 1 { 0x05 } else { 0x06 };
            let _ = g.tx.try_send(RawInputEvent::MouseUp { button_vk, x, y });
        }
        _ => {}
    }

    CallNextHookEx(None, n_code, w_param, l_param)
}
