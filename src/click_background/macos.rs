//! macOS 后台点击实现：CGEvent 投到 HID 硬件层，事件最接近真实硬件。
//! 注意：会真实移动光标指针（半前台）；post_to_pid 对游戏/WebView 类应用经常被静默丢弃。

use anyhow::{Result, anyhow};
use core_graphics::event::CGEventTapLocation;
use std::{thread, time::Duration};
use xcap::Window;

// 权限预检：无权限时 CGEventPost 会静默失败，必须提前暴露
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// 连接时统一预检/申请权限（按点击模式分级，缺哪个报哪个）：
/// 1. 屏幕录制（窗口截图必需）
/// 2. 辅助功能（后台事件投递必需）
/// 3. 自动化（前台模式 focus 置顶必需，首次会弹系统授权框）
pub fn check_permissions(click_mode: crate::vision::ClickMode) -> Result<()> {
    unsafe {
        if !CGPreflightScreenCaptureAccess() {
            CGRequestScreenCaptureAccess();
            anyhow::bail!(
                "缺少「屏幕录制」权限: 系统设置 -> 隐私与安全性 -> 屏幕录制, 给终端/IDE 勾选授权后重启程序"
            );
        }
    }
    println!("[权限] 屏幕录制 ✅");

    if click_mode == crate::vision::ClickMode::Background {
        check_accessibility()?;
        println!("[权限] 辅助功能 ✅");
    }

    if click_mode == crate::vision::ClickMode::Foreground {
        let out = std::process::Command::new("osascript")
            .args([
                "-e",
                "tell application \"System Events\" to get name of first application process",
            ])
            .output()?;
        if !out.status.success() {
            anyhow::bail!(
                "缺少「自动化」权限: 系统设置 -> 隐私与安全性 -> 自动化, 允许终端/IDE 控制「System Events」"
            );
        }
        println!("[权限] 自动化 ✅");
    }

    Ok(())
}

fn check_accessibility() -> Result<()> {
    let granted = unsafe { CGPreflightListenEventAccess() };
    if granted {
        return Ok(());
    }

    // 没权限 → 主动弹系统授权框；返回 true 表示当前已授权
    let requested = unsafe { CGRequestListenEventAccess() };
    if requested {
        return Ok(());
    }
    anyhow::bail!(
        "缺少辅助功能权限: 系统设置 -> 隐私与安全性 -> 辅助功能, 给运行本程序的终端/IDE 勾选授权"
    )
}

pub fn click(window: &Window, rel_x: f32, rel_y: f32) -> Result<()> {
    // 命中测试看的是屏幕最上层窗口。你 post(HID) 发出的事件进入系统事件流后，系统会做 hit-test：哪个窗口在这个坐标的最上层，事件就给谁。目标窗口在后台 = 被别的窗口盖住 = 点击落到盖在它上面的窗口，根本到不了你的目标。
    use core_graphics::display::CGDisplay;
    use core_graphics::event::{CGEvent, CGEventType, CGMouseButton};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    use core_graphics::geometry::CGPoint;

    // 激活前台（pid 投递对自绘/游戏界面仍需窗口在前台才稳）
    #[cfg(target_os = "macos")]
    {
        use std::process::Command;
        let pid = window.pid()?;
        let script = format!(
            "tell application \"System Events\" to set frontmost of the first process whose unix id is {} to true",
            pid
        );
        Command::new("osascript").args(["-e", &script]).output()?;
        std::thread::sleep(Duration::from_millis(150)); // 等窗口切到前台
    }

    check_accessibility()?;

    let pid = window.pid()? as i32; // ✅ 目标 pid

    let pt = CGPoint::new(
        window.x()? as f64 + window.width()? as f64 * rel_x as f64,
        window.y()? as f64 + window.height()? as f64 * rel_y as f64,
    );

    let screen_bounds = CGDisplay::main().bounds();
    println!(
        "[pid点击] pid={} | 窗口: ({},{}) {}x{} | 主屏: {}x{} | 目标: ({:.0},{:.0}) | rel: ({:.3},{:.3})",
        pid,
        window.x()?,
        window.y()?,
        window.width()?,
        window.height()?,
        screen_bounds.size.width,
        screen_bounds.size.height,
        pt.x,
        pt.y,
        rel_x,
        rel_y
    );

    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
        .map_err(|_| anyhow!("创建 CGEventSource 失败"))?;

    let moved = CGEvent::new_mouse_event(
        source.clone(),
        CGEventType::MouseMoved,
        pt,
        CGMouseButton::Left,
    )
    .map_err(|_| anyhow!("创建 MouseMoved 失败"))?;
    moved.post_to_pid(pid); // ✅ 改 pid
    // moved.post(CGEventTapLocation::HID);
    thread::sleep(Duration::from_millis(30));

    let mouse_down = CGEvent::new_mouse_event(
        source.clone(),
        CGEventType::LeftMouseDown,
        pt,
        CGMouseButton::Left,
    )
    .map_err(|_| anyhow!("创建 LeftMouseDown 失败"))?;
    let mouse_up =
        CGEvent::new_mouse_event(source, CGEventType::LeftMouseUp, pt, CGMouseButton::Left)
            .map_err(|_| anyhow!("创建 LeftMouseUp 失败"))?;

    mouse_down.set_integer_value_field(1, 1);
    mouse_up.set_integer_value_field(1, 1);

    mouse_down.post_to_pid(pid); // ✅ 改 pid
    // mouse_down.post(CGEventTapLocation::HID);
    thread::sleep(Duration::from_millis(50));
    mouse_up.post_to_pid(pid); // ✅ 改 pid
    // mouse_up.post(CGEventTapLocation::HID);
    Ok(())
}
