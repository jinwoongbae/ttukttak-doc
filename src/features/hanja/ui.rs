//! 한자 변환 on screen.

/// Whether the 한자 key went down since the last look.
#[cfg(windows)]
pub fn hanja_key_pressed() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    const VK_HANJA: i32 = 0x19;
    // The low bit: pressed since the last call; the high bit: held down now.
    static WAS_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let st = unsafe { GetAsyncKeyState(VK_HANJA) };
    let down = st < 0;
    let was = WAS_DOWN.swap(down, std::sync::atomic::Ordering::Relaxed);
    (down && !was) || (!down && st & 1 != 0)
}
#[cfg(not(windows))]
pub fn hanja_key_pressed() -> bool {
    false
}
