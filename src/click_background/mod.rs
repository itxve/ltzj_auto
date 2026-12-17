//! 后台静默点击模块：把左键单击投递到窗口的归一化坐标处（不移动物理鼠标）
//! 平台实现拆分：macos.rs（CGEvent 会话层投递）、windows.rs（Win32 PostMessageW）

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use anyhow::Result;
use xcap::Window;

/// 在窗口的 (rel_x, rel_y) 归一化坐标处执行一次后台左键单击
pub fn run(window: &Window, rel_x: f32, rel_y: f32) -> Result<()> {
    #[cfg(target_os = "macos")]
    return macos::click(window, rel_x, rel_y);

    #[cfg(target_os = "windows")]
    return windows::click(window, rel_x, rel_y);

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    anyhow::bail!("当前平台不支持后台点击")
}

/// 连接窗口时统一预检/申请系统权限（屏幕录制、辅助功能、自动化，按点击模式分级）
#[cfg(target_os = "macos")]
pub fn check_permissions(mode: crate::vision::ClickMode) -> Result<()> {
    macos::check_permissions(mode)
}

#[cfg(not(target_os = "macos"))]
pub fn check_permissions(_mode: crate::vision::ClickMode) -> Result<()> {
    Ok(())
}
