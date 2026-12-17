//! GUI 界面实现：任务按钮 + 实时日志面板

use super::{Cmd, Status};
use crate::vision::ClickMode;
use eframe::egui;
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

/// 日志环形缓冲（最新 1000 行）
pub type LogBuffer = Arc<Mutex<VecDeque<String>>>;

const MODES: [&str; 2] = ["后台静默", "前台物理"];

/// egui 默认字体不含中文（显示为方块），加载系统中文字体
fn install_cjk_font(ctx: &egui::Context) {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &[
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/STHeiti Light.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
        ]
    } else if cfg!(target_os = "windows") {
        &[
            "C:\\Windows\\Fonts\\msyh.ttc",
            "C:\\Windows\\Fonts\\simhei.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        ]
    };

    let Some(path) = candidates.iter().find(|p| std::path::Path::new(p).exists()) else {
        eprintln!("未找到系统中文字体，GUI 中文可能显示为方块");
        return;
    };
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };

    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert("cjk".into(), egui::FontData::from_owned(bytes).into());
    // 界面字体：中文字体放最前；日志等宽字体：追加到末尾，拉丁字符保持等宽、中文回退
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, "cjk".into());
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .push("cjk".into());
    ctx.set_fonts(fonts);
}

pub struct TaskApp {
    keyword: String,
    mode_idx: usize,
    cmd_tx: Sender<Cmd>,
    status_rx: Receiver<Status>,
    logs: LogBuffer,
    connected: bool,
    running: Option<String>,
    notice: String,
    /// (id, name)
    tasks: Vec<(String, String)>,
}

impl TaskApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        cmd_tx: Sender<Cmd>,
        status_rx: Receiver<Status>,
        logs: LogBuffer,
    ) -> Self {
        install_cjk_font(&cc.egui_ctx);
        let tasks = crate::tasks::all_tasks()
            .into_iter()
            .map(|t| (t.id().to_string(), t.name().to_string()))
            .collect();
        Self {
            keyword: "雷霆".into(),
            mode_idx: 1,
            cmd_tx,
            status_rx,
            logs,
            connected: false,
            running: None,
            notice: String::new(),
            tasks,
        }
    }

    fn poll_status(&mut self, ctx: &egui::Context) {
        while let Ok(s) = self.status_rx.try_recv() {
            match s {
                Status::Connected => {
                    self.connected = true;
                    self.running = None;
                    self.notice = "✅ 已连接窗口".into();
                }
                Status::Disconnected => {
                    self.connected = false;
                    self.running = None;
                    self.notice = "🔌 已断开连接".into();
                }
                Status::Running(name) => {
                    let task_starting = self.running.is_none();
                    self.running = Some(name);
                    // 前台物理模式：任务执行期间最小化 GUI，避免挡在游戏窗口前面抢点击
                    if task_starting && self.mode_idx == 1 {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                }
                Status::Done(msg) => {
                    self.running = None;
                    self.notice = format!("✅ {msg}");
                    self.restore_if_minimized(ctx);
                }
                Status::Error(e) => {
                    self.running = None;
                    self.notice = format!("❌ {e}");
                    self.restore_if_minimized(ctx);
                }
            }
        }
    }

    /// 前台模式任务结束后恢复 GUI 窗口
    fn restore_if_minimized(&self, ctx: &egui::Context) {
        if self.mode_idx == 1 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        }
    }
}

impl eframe::App for TaskApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_status(ctx);

        // 关键：egui 只在有输入事件时重绘，等待连接/任务结果期间必须主动请求重绘，
        // 否则 spinner 和日志面板不会刷新，看起来像界面卡住
        ctx.request_repaint_after(std::time::Duration::from_millis(
            if self.running.is_some() { 100 } else { 300 },
        ));

        // ===== 顶部：连接控制 =====
        egui::TopBottomPanel::top("connect").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("窗口关键字:");
                ui.add(egui::TextEdit::singleline(&mut self.keyword).desired_width(110.0));
                egui::ComboBox::from_id_salt("click_mode")
                    .selected_text(MODES[self.mode_idx])
                    .show_ui(ui, |ui| {
                        for (i, m) in MODES.iter().enumerate() {
                            ui.selectable_value(&mut self.mode_idx, i, *m);
                        }
                    });
                let label = if self.connected {
                    "重连"
                } else {
                    "连接窗口"
                };
                if ui
                    .add_enabled(self.running.is_none(), egui::Button::new(label))
                    .clicked()
                {
                    let mode = if self.mode_idx == 0 {
                        ClickMode::Background
                    } else {
                        ClickMode::Foreground
                    };
                    self.connected = false;
                    let _ = self.cmd_tx.send(Cmd::Connect {
                        keyword: self.keyword.clone(),
                        mode,
                    });
                }
                if self.running.is_some() {
                    ui.spinner();
                    ui.label(format!("执行中: {}", self.running.as_deref().unwrap_or("")));
                }
                // 断开连接：已连接且空闲时可用
                if self.connected
                    && ui
                        .add_enabled(self.running.is_none(), egui::Button::new("🔌 断开连接"))
                        .clicked()
                {
                    self.connected = false;
                    let _ = self.cmd_tx.send(Cmd::Disconnect);
                }
            });
            if !self.notice.is_empty() {
                ui.label(&self.notice);
            }
            ui.separator();
        });

        // ===== 任务按钮区 =====
        egui::TopBottomPanel::top("tasks").show(ctx, |ui| {
            ui.label("任务列表（点按钮执行）:");
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                for (id, name) in &self.tasks {
                    let enabled = self.connected && self.running.is_none();
                    if ui.add_enabled(enabled, egui::Button::new(name)).clicked() {
                        self.running = Some(name.clone());
                        let _ = self.cmd_tx.send(Cmd::RunTask(id.clone()));
                    }
                }
            });
            ui.separator();
        });

        // ===== 日志面板 =====
        // 崩溃后的毒锁也照常读取，避免 UI 跟着崩
        let lines: Vec<String> = self
            .logs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect();
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.label("运行日志:");
            egui::ScrollArea::both()
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for line in &lines {
                        // 禁止换行：每行恒定占一行，避免高度估计偏差导致的抖动
                        ui.add(
                            egui::Label::new(egui::RichText::new(line).monospace())
                                .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    }
                });
        });
    }
}
