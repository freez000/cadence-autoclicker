use crate::models::RateMode;

/// Minimal deterministic PRNG (zero extra crate dependencies) for bounded jitter.
#[derive(Debug, Clone)]
pub struct XorShift64Rng {
    state: u64,
}

impl XorShift64Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed },
        }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Returns a signed offset in `[-max_abs, +max_abs]`.
    pub fn next_signed(&mut self, max_abs: u64) -> i64 {
        if max_abs == 0 {
            return 0;
        }
        let span = max_abs.saturating_mul(2).saturating_add(1);
        let raw = self.next_u64() % span;
        raw as i64 - max_abs as i64
    }
}

pub fn effective_interval_ms(rate_mode: RateMode, rate_per_sec: f64, interval_ms: u64) -> u64 {
    match rate_mode {
        RateMode::Cps => {
            if !rate_per_sec.is_finite() || rate_per_sec <= 0.0 {
                return 1000;
            }
            (1000.0 / rate_per_sec).round().clamp(1.0, 3_600_000.0) as u64
        }
        RateMode::IntervalMs => interval_ms.clamp(1, 3_600_000),
    }
}

pub fn compute_jittered_interval_ms(
    base_ms: u64,
    jitter_enabled: bool,
    jitter_ms: u64,
    rng: &mut XorShift64Rng,
) -> u64 {
    let clamped_base = base_ms.clamp(1, 3_600_000);
    if !jitter_enabled || jitter_ms == 0 {
        return clamped_base;
    }
    let delta = rng.next_signed(jitter_ms);
    let result = clamped_base as i128 + delta as i128;
    result.clamp(1, 3_600_000) as u64
}

/// Normalizes physical virtual-desktop pixel coordinates into Win32 `0..=65535` space.
/// Handles multi-monitor setups with negative origin coordinates (`vx < 0` or `vy < 0`).
pub fn normalize_virtual_desktop(
    x: i32,
    y: i32,
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
) -> (i32, i32) {
    let dw = (vw as i64 - 1).max(1);
    let dh = (vh as i64 - 1).max(1);
    let nx = ((x as i64 - vx as i64) * 65535 + dw / 2) / dw;
    let ny = ((y as i64 - vy as i64) * 65535 + dh / 2) / dh;
    (nx.clamp(0, 65535) as i32, ny.clamp(0, 65535) as i32)
}

/// Packs signed client-area coordinates into a Win32 mouse `LPARAM` (`MAKELPARAM`).
/// Clamps to `i16::MIN..=i16::MAX` and masks to `u16` so negative coordinates never sign-extend.
pub fn pack_client_lparam(cx: i32, cy: i32) -> isize {
    let x = cx.clamp(i16::MIN as i32, i16::MAX as i32) as i16 as u16 as usize;
    let y = cy.clamp(i16::MIN as i32, i16::MAX as i32) as i16 as u16 as usize;
    ((y << 16) | x) as isize
}

/// Builds a Win32 `WM_KEYDOWN` / `WM_KEYUP` `LPARAM` from scan code, extended flag, and key-up flag.
pub fn pack_key_lparam(scan: u16, extended: bool, key_up: bool) -> isize {
    let mut lp: u32 = 1; // repeat count = 1
    lp |= (scan as u32 & 0xFF) << 16;
    if extended {
        lp |= 1 << 24;
    }
    if key_up {
        lp |= (1 << 30) | (1 << 31);
    }
    lp as isize
}

/// Returns true for Windows extended virtual keys that require `KEYEVENTF_EXTENDEDKEY`.
pub fn is_extended_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x03 // VK_CANCEL
        | 0x21 // VK_PRIOR (Page Up)
        | 0x22 // VK_NEXT (Page Down)
        | 0x23 // VK_END
        | 0x24 // VK_HOME
        | 0x25 // VK_LEFT
        | 0x26 // VK_UP
        | 0x27 // VK_RIGHT
        | 0x28 // VK_DOWN
        | 0x2C // VK_SNAPSHOT
        | 0x2D // VK_INSERT
        | 0x2E // VK_DELETE
        | 0x5B // VK_LWIN
        | 0x5C // VK_RWIN
        | 0x5D // VK_APPS
        | 0x6F // VK_DIVIDE
        | 0x90 // VK_NUMLOCK
        | 0xA3 // VK_RCONTROL
        | 0xA5 // VK_RMENU
    )
}

/// Human-readable uppercase keycap legend for Windows virtual-key codes.
pub fn vk_to_label(vk: u16) -> String {
    match vk {
        0x01 => "LMB".to_string(),
        0x02 => "RMB".to_string(),
        0x04 => "MMB".to_string(),
        0x05 => "M4".to_string(),
        0x06 => "M5".to_string(),
        0x08 => "BKSP".to_string(),
        0x09 => "TAB".to_string(),
        0x0D => "ENTER".to_string(),
        0x10 | 0xA0 => "SHIFT".to_string(),
        0xA1 => "RSHIFT".to_string(),
        0x11 | 0xA2 => "CTRL".to_string(),
        0xA3 => "RCTRL".to_string(),
        0x12 | 0xA4 => "ALT".to_string(),
        0xA5 => "RALT".to_string(),
        0x13 => "PAUSE".to_string(),
        0x14 => "CAPS".to_string(),
        0x1B => "ESC".to_string(),
        0x20 => "SPACE".to_string(),
        0x21 => "PGUP".to_string(),
        0x22 => "PGDN".to_string(),
        0x23 => "END".to_string(),
        0x24 => "HOME".to_string(),
        0x25 => "LEFT".to_string(),
        0x26 => "UP".to_string(),
        0x27 => "RIGHT".to_string(),
        0x28 => "DOWN".to_string(),
        0x2C => "PRTSC".to_string(),
        0x2D => "INS".to_string(),
        0x2E => "DEL".to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x5B => "WIN".to_string(),
        0x5C => "RWIN".to_string(),
        0x5D => "MENU".to_string(),
        0x60..=0x69 => format!("NUM{}", vk - 0x60),
        0x6A => "NUM*".to_string(),
        0x6B => "NUM+".to_string(),
        0x6D => "NUM-".to_string(),
        0x6E => "NUM.".to_string(),
        0x6F => "NUM/".to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x90 => "NUMLK".to_string(),
        0x91 => "SCRLK".to_string(),
        0xBA => ";".to_string(),
        0xBB => "=".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0xBE => ".".to_string(),
        0xBF => "/".to_string(),
        0xC0 => "`".to_string(),
        0xDB => "[".to_string(),
        0xDC => "\\".to_string(),
        0xDD => "]".to_string(),
        0xDE => "'".to_string(),
        _ => format!("VK_{:02X}", vk),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_jitter_returns_exact_base() {
        let mut rng = XorShift64Rng::new(42);
        assert_eq!(compute_jittered_interval_ms(80, false, 20, &mut rng), 80);
        assert_eq!(compute_jittered_interval_ms(80, true, 0, &mut rng), 80);
    }

    #[test]
    fn jitter_is_bounded_and_clamped_above_one_ms() {
        let mut rng = XorShift64Rng::new(123456);
        for _ in 0..200 {
            let v = compute_jittered_interval_ms(10, true, 25, &mut rng);
            assert!((1..=35).contains(&v), "out of bounds: {}", v);
        }
    }

    #[test]
    fn effective_interval_converts_cps_and_interval() {
        assert_eq!(effective_interval_ms(RateMode::Cps, 20.0, 500), 50);
        assert_eq!(effective_interval_ms(RateMode::Cps, 1000.0, 500), 1);
        assert_eq!(effective_interval_ms(RateMode::IntervalMs, 20.0, 125), 125);
        assert_eq!(effective_interval_ms(RateMode::IntervalMs, 20.0, 0), 1);
    }

    #[test]
    fn normalize_virtual_desktop_handles_negative_origin() {
        let (x0, y0) = normalize_virtual_desktop(-1920, 0, -1920, 0, 3840, 1080);
        let (x1, y1) = normalize_virtual_desktop(1919, 1079, -1920, 0, 3840, 1080);
        assert_eq!((x0, y0), (0, 0));
        assert_eq!((x1, y1), (65535, 65535));
    }

    #[test]
    fn extended_vk_classification_matches_win32() {
        assert!(is_extended_vk(0x25)); // LEFT
        assert!(is_extended_vk(0x2E)); // DELETE
        assert!(is_extended_vk(0xA3)); // RCTRL
        assert!(!is_extended_vk(0x41)); // A
        assert!(!is_extended_vk(0x20)); // SPACE
    }

    #[test]
    fn vk_to_label_formats_common_keys() {
        assert_eq!(vk_to_label(0x45), "E");
        assert_eq!(vk_to_label(0x75), "F6");
        assert_eq!(vk_to_label(0x20), "SPACE");
        assert_eq!(vk_to_label(0x05), "M4");
    }

    #[test]
    fn pack_client_lparam_handles_positive_negative_and_extremes() {
        assert_eq!(pack_client_lparam(10, 20), (20 << 16) | 10);
        let neg = pack_client_lparam(-5, -10) as u32;
        assert_eq!((neg & 0xFFFF) as u16 as i16, -5);
        assert_eq!((neg >> 16) as u16 as i16, -10);
        let clamped = pack_client_lparam(100_000, -100_000) as u32;
        assert_eq!((clamped & 0xFFFF) as u16 as i16, i16::MAX);
        assert_eq!((clamped >> 16) as u16 as i16, i16::MIN);
    }

    #[test]
    fn pack_key_lparam_sets_scan_extended_and_up_bits() {
        let down = pack_key_lparam(0x12, false, false) as u32;
        assert_eq!(down & 0xFFFF, 1);
        assert_eq!((down >> 16) & 0xFF, 0x12);
        assert_eq!((down >> 24) & 1, 0);
        assert_eq!((down >> 30) & 3, 0);

        let up_ext = pack_key_lparam(0x4B, true, true) as u32;
        assert_eq!((up_ext >> 16) & 0xFF, 0x4B);
        assert_eq!((up_ext >> 24) & 1, 1);
        assert_eq!((up_ext >> 30) & 3, 3);
    }
}
