use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use crossbeam_channel::{bounded, Sender};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW, RegisterClassW,
    SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, HTTRANSPARENT, HWND_TOPMOST,
    MA_NOACTIVATE, MSG, PM_REMOVE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
    ULW_ALPHA, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

// Odd dimension so center pixel (22, 22) aligns 1:1 with target screen coordinate (x, y).
const RETICLE_SIZE: i32 = 45;
const RETICLE_HALF: i32 = RETICLE_SIZE / 2;

enum ReticleCmd {
    ShowAt { x: i32, y: i32 },
    Hide,
}

/// Pure-Win32 layered click-through target reticle overlay (~200 KB RAM, 0% idle CPU).
/// Never registered in OwnAppContext: WS_EX_LAYERED | WS_EX_TRANSPARENT makes WindowFromPoint
/// skip the reticle automatically so synthetic clicks land directly on the target pixel.
pub struct ReticleOverlay {
    tx: Sender<ReticleCmd>,
    hwnd: Arc<AtomicIsize>,
    quit: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ReticleOverlay {
    pub fn start() -> Self {
        let (tx, rx) = bounded::<ReticleCmd>(64);
        let hwnd_store = Arc::new(AtomicIsize::new(0));
        let hwnd_thread = Arc::clone(&hwnd_store);
        let quit = Arc::new(AtomicBool::new(false));
        let quit_thread = Arc::clone(&quit);

        let handle = thread::Builder::new()
            .name("cadence-reticle".to_string())
            .spawn(move || unsafe {
                let hinst: HINSTANCE = match GetModuleHandleW(None) {
                    Ok(m) => m.into(),
                    Err(_) => return,
                };
                let class_name = w!("CadenceReticleClass");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(reticle_wnd_proc),
                    hInstance: hinst,
                    lpszClassName: class_name,
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);

                let ex_style = WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW;

                let Ok(hwnd) = CreateWindowExW(
                    ex_style,
                    class_name,
                    w!("Cadence Reticle"),
                    WS_POPUP,
                    0,
                    0,
                    RETICLE_SIZE,
                    RETICLE_SIZE,
                    None,
                    None,
                    Some(hinst),
                    None,
                ) else {
                    return;
                };

                hwnd_thread.store(hwnd.0 as usize as isize, Ordering::Release);
                paint_reticle_bitmap(hwnd, 0, 0);
                let mut visible = false;

                while !quit_thread.load(Ordering::Acquire) {
                    // Always drain ALL queued commands first, coalescing ShowAt moves.
                    let mut latest_show: Option<(i32, i32)> = None;
                    let mut should_hide = false;
                    while let Ok(cmd) = rx.try_recv() {
                        match cmd {
                            ReticleCmd::ShowAt { x, y } => {
                                latest_show = Some((x, y));
                                should_hide = false;
                            }
                            ReticleCmd::Hide => {
                                latest_show = None;
                                should_hide = true;
                            }
                        }
                    }
                    if let Some((x, y)) = latest_show {
                        let _ = SetWindowPos(
                            hwnd,
                            Some(HWND_TOPMOST),
                            x - RETICLE_HALF,
                            y - RETICLE_HALF,
                            RETICLE_SIZE,
                            RETICLE_SIZE,
                            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                        visible = true;
                    } else if should_hide {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                        visible = false;
                    }

                    // Always pump Win32 window + thread messages on every iteration.
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    if quit_thread.load(Ordering::Acquire) {
                        break;
                    }
                    let wait_ms = if visible { 16 } else { 200 };
                    if let Ok(cmd) = rx.recv_timeout(std::time::Duration::from_millis(wait_ms)) {
                        match cmd {
                            ReticleCmd::ShowAt { x, y } => {
                                let _ = SetWindowPos(
                                    hwnd,
                                    Some(HWND_TOPMOST),
                                    x - RETICLE_HALF,
                                    y - RETICLE_HALF,
                                    RETICLE_SIZE,
                                    RETICLE_SIZE,
                                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                                );
                                visible = true;
                            }
                            ReticleCmd::Hide => {
                                let _ = ShowWindow(hwnd, SW_HIDE);
                                visible = false;
                            }
                        }
                    }
                }

                let _ = DestroyWindow(hwnd);
                hwnd_thread.store(0, Ordering::Release);
            })
            .ok();

        Self {
            tx,
            hwnd: hwnd_store,
            quit,
            handle,
        }
    }

    pub fn show_at(&self, x: i32, y: i32) {
        let _ = self.tx.try_send(ReticleCmd::ShowAt { x, y });
    }

    pub fn hide(&self) {
        let _ = self.tx.try_send(ReticleCmd::Hide);
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd.load(Ordering::Acquire)
    }

    pub fn shutdown(&mut self) {
        self.quit.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for ReticleOverlay {
    fn drop(&mut self) {
        self.shutdown();
    }
}

unsafe extern "system" fn reticle_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_reticle_bitmap(hwnd: HWND, pos_x: i32, pos_y: i32) {
    let screen_dc = GetDC(None);
    if screen_dc.0.is_null() {
        return;
    }
    let mem_dc = CreateCompatibleDC(Some(screen_dc));
    if mem_dc.0.is_null() {
        let _ = ReleaseDC(None, screen_dc);
        return;
    }

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: RETICLE_SIZE,
            biHeight: -RETICLE_SIZE, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let Ok(dib) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
    else {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        return;
    };

    if !bits_ptr.is_null() {
        let px = std::slice::from_raw_parts_mut(
            bits_ptr as *mut u32,
            (RETICLE_SIZE * RETICLE_SIZE) as usize,
        );
        render_monochrome_reticle(px, RETICLE_SIZE);
    }

    let old = SelectObject(mem_dc, dib.into());
    let dst = POINT {
        x: pos_x - RETICLE_HALF,
        y: pos_y - RETICLE_HALF,
    };
    let size = SIZE {
        cx: RETICLE_SIZE,
        cy: RETICLE_SIZE,
    };
    let src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };

    let _ = UpdateLayeredWindow(
        hwnd,
        Some(screen_dc),
        Some(&dst),
        Some(&size),
        Some(mem_dc),
        Some(&src),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );

    let _ = SelectObject(mem_dc, old);
    let _ = DeleteObject(dib.into());
    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(None, screen_dc);
}

fn render_monochrome_reticle(pixels: &mut [u32], size: i32) {
    let c = (size / 2) as f32;
    let ring_r = 12.0f32;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - c;
            let dy = y as f32 - c;
            let r = (dx * dx + dy * dy).sqrt();
            let ax = dx.abs();
            let ay = dy.abs();

            // Outer contrast halo (black) + crisp monochrome white geometry:
            // 1. Subtle ring at r = 12
            let ring_dist = (r - ring_r).abs();
            let white_ring = clamp01(1.0 - (ring_dist - 0.5).max(0.0));
            let black_ring = clamp01(1.0 - (ring_dist - 1.5).max(0.0)) * 0.82;

            // 2. Crosshair arms (gap near center r in 4..20)
            let on_arm_h = ay <= 0.6 && (5.0..=20.0).contains(&ax);
            let on_arm_v = ax <= 0.6 && (5.0..=20.0).contains(&ay);
            let on_arm_h_bg = ay <= 1.6 && (4.0..=21.0).contains(&ax);
            let on_arm_v_bg = ax <= 1.6 && (4.0..=21.0).contains(&ay);
            let white_cross = if on_arm_h || on_arm_v { 1.0 } else { 0.0 };
            let black_cross = if on_arm_h_bg || on_arm_v_bg { 0.82 } else { 0.0 };

            // 3. Exact center 2px pip
            let white_pip = if r <= 1.15 { 1.0 } else { 0.0 };
            let black_pip = if r <= 2.15 { 0.85 } else { 0.0 };

            let white_a = white_ring.max(white_cross).max(white_pip);
            let black_a = black_ring.max(black_cross).max(black_pip);

            // Composite white over black into premultiplied BGRA.
            let out_a = (white_a + black_a * (1.0 - white_a)).clamp(0.0, 1.0);
            let premul_rgb = (white_a * 255.0).round().clamp(0.0, 255.0) as u32;
            let a_byte = (out_a * 255.0).round().clamp(0.0, 255.0) as u32;
            let argb = (a_byte << 24) | (premul_rgb << 16) | (premul_rgb << 8) | premul_rgb;
            pixels[(y * size + x) as usize] = argb;
        }
    }
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}
