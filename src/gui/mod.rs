//! GUI 模块：egui 界面触发任务
//! 架构：UI 线程只管渲染；worker 线程独占持有 VisionBot，
//! 通过命令/状态两个 mpsc 通道通信；stdout 被管道劫持进日志面板。

pub mod app;

use crate::vision::{ClickMode, VisionBot};
use anyhow::{Result, anyhow};
use app::LogBuffer;
use eframe::egui;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

/// UI -> worker 命令
pub enum Cmd {
    Connect { keyword: String, mode: ClickMode },
    RunTask(String),
    Disconnect,
}

/// worker -> UI 状态
pub enum Status {
    Connected,
    Disconnected,
    Running(String),
    Done(String),
    Error(String),
}

pub fn run() -> Result<()> {
    let logs: LogBuffer = Default::default();
    start_stdout_capture(logs.clone());

    let (cmd_tx, cmd_rx) = channel::<Cmd>();
    let (status_tx, status_rx) = channel::<Status>();
    std::thread::spawn(move || {
        // worker 崩溃时回传错误，避免 UI 无限转圈
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            worker_loop(cmd_rx, status_tx.clone());
        }));
        if let Err(p) = result {
            let msg = p
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "未知 panic".into());
            println!("[worker] ❌ 后台线程崩溃: {msg}");
            let _ = status_tx.send(Status::Error(format!("后台线程崩溃: {msg}")));
        }
    });

    let options = eframe::NativeOptions {
        viewport: egui_viewport(),
        // 记住上次手动调整过的窗口大小/位置，重启后恢复
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native(
        "ltzj_auto",
        options,
        Box::new(move |cc| Ok(Box::new(app::TaskApp::new(cc, cmd_tx, status_rx, logs)))),
    )
    .map_err(|e| anyhow!("GUI 运行失败: {e}"))
}

fn egui_viewport() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("雷霆战机任务助手")
        .with_inner_size([520.0, 360.0])
        .with_maximize_button(false)
        .with_minimize_button(false)
        .with_resizable(false)
}

fn worker_loop(cmd_rx: Receiver<Cmd>, status_tx: Sender<Status>) {
    let mut bot: Option<VisionBot> = None;

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            Cmd::Connect { keyword, mode } => {
                println!(
                    "[worker] 开始连接窗口: 关键字「{keyword}」模式 {mode:?}（首次初始化 OCR 引擎可能较慢）..."
                );
                let _ = status_tx.send(Status::Running("连接窗口".into()));
                match VisionBot::connect(&keyword, mode) {
                    Ok(mut b) => {
                        bot = Some(b);
                        let _ = status_tx.send(Status::Connected);
                        println!("[worker] ✅ 已连接窗口「{}」", keyword);
                    }
                    Err(e) => {
                        println!("[worker] ❌ 连接失败: {e}");
                        let _ = status_tx.send(Status::Error(format!("连接失败: {e}")));
                    }
                }
            }
            Cmd::Disconnect => {
                // 直接 drop VisionBot，释放窗口绑定/OCR/鼠标控制器资源
                bot = None;
                println!("[worker] 🔌 已断开窗口连接");
                let _ = status_tx.send(Status::Disconnected);
            }
            Cmd::RunTask(id) => {
                let Some(b) = bot.as_mut() else {
                    let _ =
                        status_tx.send(Status::Error("尚未连接窗口，请先点「连接窗口」".into()));
                    continue;
                };
                let task = crate::tasks::all_tasks().into_iter().find(|t| t.id() == id);
                let Some(task) = task else {
                    let _ = status_tx.send(Status::Error(format!("未找到任务 {id}")));
                    continue;
                };

                let _ = status_tx.send(Status::Running(task.name().to_string()));
                // 前台物理模式：点任务按钮会让 GUI 抢走焦点，任务开始前必须把目标窗口置顶，
                // 否则 enigo 的物理点击全落在 GUI 自己身上
                if b.click_mode == ClickMode::Foreground {
                    if let Err(e) = b.focus() {
                        println!("[worker] ⚠️ 任务开始前置顶失败: {e}");
                    }
                    thread::sleep(Duration::from_millis(300));
                }
                match task.run(b) {
                    Ok(report) => {
                        let _ = status_tx.send(Status::Done(format!(
                            "[{}] {}",
                            task.name(),
                            report.message
                        )));
                    }
                    Err(e) => {
                        let _ =
                            status_tx.send(Status::Error(format!("[{}] 失败: {e}", task.name())));
                    }
                }
            }
        }
    }
}

/// 劫持 stdout：管道 + dup2，所有 println! 输出进日志面板（GUI 模式不再回显终端）
#[cfg(unix)]
fn start_stdout_capture(logs: LogBuffer) {
    unsafe {
        let mut fds = [0 as libc::c_int; 2];
        if libc::pipe(fds.as_mut_ptr()) != 0 {
            return; // 管道创建失败就静默跳过
        }
        let (read_fd, write_fd) = (fds[0], fds[1]);
        libc::dup2(write_fd, libc::STDOUT_FILENO);
        libc::close(write_fd);

        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                let n = libc::read(read_fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len());
                if n <= 0 {
                    break;
                }
                let n = n as usize;
                let s = String::from_utf8_lossy(&buf[..n]).to_string();
                let mut g = logs.lock().unwrap_or_else(|e| e.into_inner());
                for line in s.lines() {
                    if g.len() >= 1000 {
                        g.pop_front();
                    }
                    g.push_back(line.to_string());
                }
            }
        });
    }
}

#[cfg(not(unix))]
fn start_stdout_capture(_logs: LogBuffer) {
    println!("当前平台不支持日志面板捕获，日志仅输出到终端");
}
