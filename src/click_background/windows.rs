//! Windows 后台点击实现：Win32 PostMessageW 向窗口句柄投递 WM_LBUTTONDOWN/UP，
//! 支持子窗口命中（ChildWindowFromPoint），窗口可被遮挡。

use anyhow::Result;
use std::{thread, time::Duration};
use xcap::Window;

pub fn click(window: &Window, rel_x: f32, rel_y: f32) -> Result<()> {
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::ScreenToClient;
    use windows::Win32::UI::WindowsAndMessaging::{
        ChildWindowFromPoint, PostMessageW, WM_LBUTTONDOWN, WM_LBUTTONUP,
    };

    let raw_hwnd = window.id()? as isize;
    let main_hwnd = HWND(raw_hwnd as *mut core::ffi::c_void);

    let win_x = window.x()?;
    let win_y = window.y()?;
    let win_w = window.width()? as f32;
    let win_h = window.height()? as f32;

    let mut pt = POINT {
        x: win_x + (win_w * rel_x) as i32,
        y: win_y + (win_h * rel_y) as i32,
    };

    unsafe {
        let _ = ScreenToClient(main_hwnd, &mut pt);
        let mut target_hwnd = main_hwnd;
        let child = ChildWindowFromPoint(main_hwnd, pt);
        if !child.is_invalid() && child != main_hwnd {
            target_hwnd = child;
            let mut screen_pt = POINT {
                x: win_x + (win_w * rel_x) as i32,
                y: win_y + (win_h * rel_y) as i32,
            };
            let _ = ScreenToClient(target_hwnd, &mut screen_pt);
            pt = screen_pt;
        }
        let lparam = LPARAM(((pt.y & 0xFFFF) << 16 | (pt.x & 0xFFFF)) as isize);
        let _ = PostMessageW(target_hwnd, WM_LBUTTONDOWN, WPARAM(1), lparam);
        thread::sleep(Duration::from_millis(50));
        let _ = PostMessageW(target_hwnd, WM_LBUTTONUP, WPARAM(0), lparam);
    }
    Ok(())
}
