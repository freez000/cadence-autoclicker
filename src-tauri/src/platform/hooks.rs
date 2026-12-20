use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};

use crossbeam_channel::Sender;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_LOWER_IL_INJECTED,
    LLMHF_INJECTED, LLMHF_LOWER_IL_INJECTED, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEMOVE, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    WM_XBUTTONDOWN, WM_XBUTTONUP,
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
}

static HOOK_GLOBALS: OnceLock<HookGlobals> = OnceLock::new();

pub struct GlobalHookThread {
    thread_id: Arc<AtomicU32>,
    capture_mode: Arc<AtomicU8>,
    record_moves: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl GlobalHookThread {
    pub fn start(tx: Sender<RawInputEvent>) -> Result<Self, String> {
        let capture_mode = Arc::new(AtomicU8::new(HOOK_MODE_NORMAL));
        let record_moves = Arc::new(AtomicBool::new(false));
        let thread_id = Arc::new(AtomicU32::new(0));

        if HOOK_GLOBALS
            .set(HookGlobals {
                tx,
                capture_mode: Arc::clone(&capture_mode),
                record_moves: Arc::clone(&record_moves),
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
                // Force creation of this thread's Win32 message queue before signaling ready
                // so an immediate PostThreadMessageW(WM_QUIT) from stop() cannot race.
                let mut init_msg = MSG::default();
                let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);
                tid_clone.store(GetCurrentThreadId(), Ordering::Release);

                let kb_hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_hook_proc), None, 0) {
                    Ok(h) => h,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("WH_KEYBOARD_LL failed: {}", e)));
                        return;
                    }
                };
                let mouse_hook = match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0)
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
                    // Low-level hooks run on this thread's message pump.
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

    pub fn stop(&mut self) {
        let tid = self.thread_id.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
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

unsafe fn is_vk_down(vk: i32) -> bool {
    (GetAsyncKeyState(vk) as u16 & 0x8000) != 0
}

unsafe extern "system" fn kb_hook_proc(n_code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    if n_code < 0 || l_param.0 == 0 {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }
    let Some(g) = HOOK_GLOBALS.get() else {
        return CallNextHookEx(None, n_code, w_param, l_param);
    };

    let kb = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
    let injected_mask = LLKHF_INJECTED.0 | LLKHF_LOWER_IL_INJECTED.0;
    if (kb.flags.0 & injected_mask) != 0 || kb.dwExtraInfo == SELF_INJECT_TAG {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    let msg = w_param.0 as u32;
    let vk = kb.vkCode as u16;
    let extended = (kb.flags.0 & LLKHF_EXTENDED.0) != 0;
    let mode = g.capture_mode.load(Ordering::Acquire);

    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        let ctrl = is_vk_down(VK_CONTROL.0 as i32);
        let alt = is_vk_down(VK_MENU.0 as i32);
        let shift = is_vk_down(VK_SHIFT.0 as i32);
        let _ = g.tx.try_send(RawInputEvent::KeyDown {
            vk,
            extended,
            ctrl,
            alt,
            shift,
        });
        // Swallow captured non-modifier key so it doesn't type into focused apps.
        if mode == HOOK_MODE_CAPTURE_KEY && !matches!(vk, 0x10..=0x12 | 0xA0..=0xA5) {
            return LRESULT(1);
        }
    } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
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
    let injected_mask = LLMHF_INJECTED | LLMHF_LOWER_IL_INJECTED;
    if (ms.flags & injected_mask) != 0 || ms.dwExtraInfo == SELF_INJECT_TAG {
        return CallNextHookEx(None, n_code, w_param, l_param);
    }

    let msg = w_param.0 as u32;
    let x = ms.pt.x;
    let y = ms.pt.y;
    let mode = g.capture_mode.load(Ordering::Acquire);

    match msg {
        WM_MOUSEMOVE => {
            if g.record_moves.load(Ordering::Relaxed) {
                let _ = g.tx.try_send(RawInputEvent::MouseMove { x, y });
            }
        }
        WM_LBUTTONDOWN => {
            let _ = g.tx.try_send(RawInputEvent::MouseDown {
                button_vk: 0x01,
                x,
                y,
            });
            if mode == HOOK_MODE_PICK_POINT {
                return LRESULT(1);
            }
        }
        WM_LBUTTONUP => {
            let _ = g.tx.try_send(RawInputEvent::MouseUp {
                button_vk: 0x01,
                x,
                y,
            });
        }
        WM_RBUTTONDOWN => {
            let _ = g.tx.try_send(RawInputEvent::MouseDown {
                button_vk: 0x02,
                x,
                y,
            });
        }
        WM_RBUTTONUP => {
            let _ = g.tx.try_send(RawInputEvent::MouseUp {
                button_vk: 0x02,
                x,
                y,
            });
        }
        WM_MBUTTONDOWN => {
            let _ = g.tx.try_send(RawInputEvent::MouseDown {
                button_vk: 0x04,
                x,
                y,
            });
            if mode == HOOK_MODE_CAPTURE_KEY {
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
            let _ = g.tx.try_send(RawInputEvent::MouseDown { button_vk, x, y });
            if mode == HOOK_MODE_CAPTURE_KEY {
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
