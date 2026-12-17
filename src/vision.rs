use anyhow::{Result, anyhow};
use enigo::{Button, Coordinate, Direction, Enigo, Mouse, Settings};
use image::{DynamicImage, GenericImageView, GrayImage};
use imageproc::template_matching::{MatchTemplateMethod, match_template};
use oar_ocr::prelude::*;
use std::{
    thread,
    time::{Duration, Instant},
};
use xcap::Window;

// 权限预检：无权限时 CGEventPost 会静默失败，必须提前暴露
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
}

fn check_accessibility() -> anyhow::Result<()> {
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

/// 点击策略模式（可在运行时随时切换取舍）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickMode {
    /// 后台静默模式：直接向窗口进程/句柄投递消息，不移动物理鼠标，允许窗口被遮挡
    Background,
    /// 前台物理模式：使用 enigo 移动系统真实鼠标并点击，兼容所有防后台检测的游戏
    Foreground,
}

#[derive(Debug, Clone, Copy)]
pub struct Roi {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Roi {
    pub const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };

    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// 已知基准图分辨率为 744x1408，直接输入像素坐标 (x, y, w, h) 生成归一化 Roi
    pub fn from_744x1408(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self::from_pixels(x, y, w, h, 744, 1408)
    }

    /// 直接对内存中的 DynamicImage 按当前 Roi 裁剪
    pub fn crop_image(&self, img: &DynamicImage) -> Result<DynamicImage> {
        let (w, h) = img.dimensions();
        let crop_x = (w as f32 * self.x) as u32;
        let crop_y = (h as f32 * self.y) as u32;
        let crop_w = ((w as f32 * self.w) as u32).min(w.saturating_sub(crop_x));
        let crop_h = ((h as f32 * self.h) as u32).min(h.saturating_sub(crop_y));

        if crop_w == 0 || crop_h == 0 {
            return Err(anyhow!(
                "Roi 裁剪区域尺寸为 0，请检查比例是否越界: {:?}",
                self
            ));
        }

        Ok(img.crop_imm(crop_x, crop_y, crop_w, crop_h))
    }

    /// 直接读取本地图片 -> 按 Roi 裁剪 -> 保存为新图片（无需连接任何窗口）
    pub fn crop_file(&self, src_path: &str, dst_path: &str) -> Result<DynamicImage> {
        let img = image::open(src_path)?;
        let cropped = self.crop_image(&img)?;
        cropped.save(dst_path)?;
        println!(
            "裁剪完成: {} -> {} (尺寸: {}x{})",
            src_path,
            dst_path,
            cropped.width(),
            cropped.height()
        );
        Ok(cropped)
    }

    /// 通用像素转相对比例辅助函数（自动处理边界裁剪，防止越界 panic）
    pub fn from_pixels(x: u32, y: u32, w: u32, h: u32, base_w: u32, base_h: u32) -> Self {
        let bw = base_w.max(1) as f32;
        let bh = base_h.max(1) as f32;

        let rx = (x as f32 / bw).clamp(0.0, 1.0);
        let ry = (y as f32 / bh).clamp(0.0, 1.0);
        let rw = (w as f32 / bw).clamp(0.0, 1.0 - rx);
        let rh = (h as f32 / bh).clamp(0.0, 1.0 - ry);

        Self {
            x: rx,
            y: ry,
            w: rw,
            h: rh,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_template_match() -> Result<()> {
        let full_img = image::open("screenshot.png")?;
        let tpl_img = image::open("src/assets/xjts.png")?;

        let report = crate::vision_utils::match_template_debug(
            &full_img,
            &tpl_img,
            Roi::new(0.003, 0.545, 0.216, 0.681),
            0.85,
            "xjts",
        )?;

        // 保底断言：只要最佳候选基本靠谱就通过，阈值判定结果看日志和 debug/xjts/ 下的图片
        assert!(
            report.best_score >= 0.7,
            "相似度 {:.4} 连保底 0.7 都没到，模板可能完全不匹配",
            report.best_score
        );
        Ok(())
    }

    #[test]
    fn test_find_text_debug() -> Result<()> {
        let full_img = image::open("screenshot.png")?;
        let ocr = OAROCRBuilder::pp_ocrv6(PpOcrV6Size::Small).build()?;

        let report = crate::vision_utils::find_text_debug(
            &ocr,
            &full_img,
            "星际探索",
            Roi::FULL,
            "ocr_test",
        )?;

        assert!(
            !report.hits.is_empty(),
            "当前截图里应该能找到「星际探索」文字，请看 debug/ocr_test/ 图片排查"
        );
        Ok(())
    }

    #[test]
    fn test_template_match_rgb() -> Result<()> {
        let full_img = image::open("screenshot.png")?;
        let tpl_img = image::open("src/assets/xjts.png")?;
        let roi = Roi::new(0.003, 0.545, 0.216, 0.681);

        let rgb = crate::vision_utils::match_template_core_rgb(&full_img, &tpl_img, roi)?
            .expect("搜索区域应大于模板");
        let gray = crate::vision_utils::match_template_core(&full_img, &tpl_img, roi)?
            .expect("搜索区域应大于模板");

        println!(
            "[对比] RGB 相似度: {:.4} @ {:?} | 灰度相似度: {:.4} @ {:?}",
            rgb.score, rgb.origin, gray.score, gray.origin
        );
        assert!(rgb.score >= 0.7, "RGB 相似度 {:.4} 异常偏低", rgb.score);
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub enum Target<'a> {
    Text(&'a str),
    Image {
        bytes: &'a [u8],
        threshold: f32,
    },
    /// RGB 三通道匹配：对颜色敏感的图标用这个（灰度化会把红/绿变成相近亮度）
    ImageRgb {
        bytes: &'a [u8],
        threshold: f32,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct MatchResult {
    pub rel_x: f32,
    pub rel_y: f32,
    pub score: f32,
}

pub struct VisionBot {
    ocr: OAROCR,
    enigo: Enigo,
    window: Window,
    pub click_mode: ClickMode,
}

impl VisionBot {
    /// 初始化引擎并指定默认点击模式
    pub fn connect(window_keyword: &str, click_mode: ClickMode) -> Result<Self> {
        println!("[connect] 1/4 初始化 OCR 引擎（首次会下载模型，可能较慢）...");
        let ocr = OAROCRBuilder::pp_ocrv6(PpOcrV6Size::Small).build()?;

        // 连接时统一预检/申请权限：屏幕录制、辅助功能、自动化（按点击模式分级）
        println!("[connect] 2/4 预检系统权限...");
        crate::click_background::check_permissions(click_mode)?;

        println!("[connect] 3/4 初始化鼠标控制器...");
        let enigo = Enigo::new(&Settings::default())?;

        println!("[connect] 4/4 扫描窗口，查找包含「{window_keyword}」的窗口...");
        let own_pid = std::process::id();
        let window = Window::all()?
            .into_iter()
            .find(|w| {
                // 排除自己进程的窗口（GUI 标题「雷ting战机任务助手」也含关键字，会被误匹配）
                w.pid().map(|p| p as u32 != own_pid).unwrap_or(true)
                    && !w.is_minimized().unwrap_or(true)
                    && (w.title().unwrap_or_default().contains(window_keyword)
                        || w.app_name().unwrap_or_default().contains(window_keyword))
            })
            .ok_or_else(|| anyhow!("未找到包含「{}」的窗口", window_keyword))?;
        println!(
            "[connect] ✅ 已绑定窗口: app={:?} title={:?}",
            window.app_name().unwrap_or_default(),
            window.title().unwrap_or_default()
        );

        Ok(Self {
            ocr,
            enigo,
            window,
            click_mode,
        })
    }

    /// 运行时动态切换点击模式
    pub fn set_click_mode(&mut self, mode: ClickMode) {
        self.click_mode = mode;
    }

    pub fn capture(&self) -> Result<DynamicImage> {
        let rgba = self.window.capture_image()?;

        let img = DynamicImage::ImageRgba8(rgba);
        img.save("screenshot.png")?;
        Ok(img)
    }

    /// 在指定 ROI 区域内查找所有包含关键字的文本及相对坐标
    pub fn find_all_texts(&self, keyword: &str, roi: Roi) -> Result<Vec<(String, MatchResult)>> {
        let full_img = self.capture()?;
        let (win_w, win_h) = full_img.dimensions();
        let crop_x = (win_w as f32 * roi.x) as u32;
        let crop_y = (win_h as f32 * roi.y) as u32;
        let crop_w = ((win_w as f32 * roi.w) as u32).min(win_w.saturating_sub(crop_x));
        let crop_h = ((win_h as f32 * roi.h) as u32).min(win_h.saturating_sub(crop_y));

        if crop_w == 0 || crop_h == 0 {
            return Ok(Vec::new());
        }

        let rgb = full_img.crop_imm(crop_x, crop_y, crop_w, crop_h).to_rgb8();
        let pages = self.ocr.predict(vec![rgb])?;
        let mut hits = Vec::new();

        if let Some(page) = pages.first() {
            for region in &page.text_regions {
                let Some(raw_text) = region.text.as_deref() else {
                    continue;
                };
                let text = raw_text.trim();
                if text.contains(keyword) {
                    let pts = &region.bounding_box.points;
                    if pts.is_empty() {
                        continue;
                    }
                    let (mut min_x, mut max_x) = (f32::MAX, f32::MIN);
                    let (mut min_y, mut max_y) = (f32::MAX, f32::MIN);
                    for p in pts {
                        min_x = min_x.min(p.x);
                        max_x = max_x.max(p.x);
                        min_y = min_y.min(p.y);
                        max_y = max_y.max(p.y);
                    }
                    let rel_x = (crop_x as f32 + (min_x + max_x) / 2.0) / win_w as f32;
                    let rel_y = (crop_y as f32 + (min_y + max_y) / 2.0) / win_h as f32;
                    hits.push((
                        text.to_string(),
                        MatchResult {
                            rel_x,
                            rel_y,
                            score: 1.0,
                        },
                    ));
                }
            }
        }

        // 按屏幕从左到右排序，优先点最左边的卡片
        hits.sort_by(|a, b| {
            a.1.rel_x
                .partial_cmp(&b.1.rel_x)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(hits)
    }

    /// RGB 三通道模板匹配：在本地大图指定的 Roi 内查找模板小图，返回归一化中心点与相似度
    /// 分数量纲与灰度匹配一致（1.0 = 完全匹配），阈值可通用
    pub fn match_in_image_rgb(
        full_img: &DynamicImage,
        tpl_img: &DynamicImage,
        roi: Roi,
        threshold: f32,
    ) -> Result<Option<MatchResult>> {
        let (win_w, win_h) = full_img.dimensions();
        let Some(best) = crate::vision_utils::match_template_core_rgb(full_img, tpl_img, roi)?
        else {
            return Ok(None);
        };

        if best.score >= threshold {
            let (tpl_w, tpl_h) = tpl_img.dimensions();
            Ok(Some(MatchResult {
                rel_x: (best.origin.0 as f32 + tpl_w as f32 / 2.0) / win_w as f32,
                rel_y: (best.origin.1 as f32 + tpl_h as f32 / 2.0) / win_h as f32,
                score: best.score,
            }))
        } else {
            Ok(None)
        }
    }

    /// 捕获当前屏幕 -> 按 Roi 裁剪子图 -> OCR 识别，返回该区域内全部文本（每个文字区域一条）
    /// OCR 偶发识别失败（返回空），所以重试多次，拿到非空结果立即返回
    pub fn ocr_text(&self, roi: Roi, retries: u32, interval: Duration) -> Result<Vec<String>> {
        for attempt in 1..=retries.max(1) {
            let frame = self.capture()?;
            let sub_img = roi.crop_image(&frame)?;
            let pages = self.ocr.predict(vec![sub_img.to_rgb8()])?;
            let mut lines = Vec::new();
            if let Some(page) = pages.first() {
                for region in &page.text_regions {
                    if let Some(text) = region.text.as_deref() {
                        let text = text.trim();
                        if !text.is_empty() {
                            lines.push(text.to_string());
                        }
                    }
                }
            }

            if !lines.is_empty() {
                return Ok(lines);
            }
            println!(
                "[ocr_text] 第 {attempt}/{retries} 次识别为空，{}",
                if attempt < retries.max(1) {
                    "稍后重试"
                } else {
                    "已达重试上限"
                }
            );
            if attempt < retries.max(1) {
                thread::sleep(interval);
            }
        }
        Ok(Vec::new())
    }

    pub fn find_in_image(
        &self,
        full_img: &DynamicImage,
        target: &Target,
        roi: Roi,
    ) -> Result<Option<MatchResult>> {
        let (win_w, win_h) = full_img.dimensions();
        let crop_x = (win_w as f32 * roi.x) as u32;
        let crop_y = (win_h as f32 * roi.y) as u32;
        let crop_w = ((win_w as f32 * roi.w) as u32).min(win_w.saturating_sub(crop_x));
        let crop_h = ((win_h as f32 * roi.h) as u32).min(win_h.saturating_sub(crop_y));

        if crop_w == 0 || crop_h == 0 {
            return Ok(None);
        }

        let sub_img = full_img.crop_imm(crop_x, crop_y, crop_w, crop_h);

        match target {
            Target::Text(keyword) => {
                let rgb = sub_img.to_rgb8();
                let pages = self.ocr.predict(vec![rgb])?;
                let Some(page) = pages.first() else {
                    return Ok(None);
                };

                for region in &page.text_regions {
                    let Some(text) = region.text.as_deref() else {
                        continue;
                    };

                    println!("[ocr] text: {}", text);

                    if text.trim().contains(keyword) {
                        let pts = &region.bounding_box.points;
                        if pts.is_empty() {
                            continue;
                        }
                        let (mut min_x, mut max_x) = (f32::MAX, f32::MIN);
                        let (mut min_y, mut max_y) = (f32::MAX, f32::MIN);
                        for p in pts {
                            min_x = min_x.min(p.x);
                            max_x = max_x.max(p.x);
                            min_y = min_y.min(p.y);
                            max_y = max_y.max(p.y);
                        }
                        let rel_x = (crop_x as f32 + (min_x + max_x) / 2.0) / win_w as f32;
                        let rel_y = (crop_y as f32 + (min_y + max_y) / 2.0) / win_h as f32;
                        return Ok(Some(MatchResult {
                            rel_x,
                            rel_y,
                            score: 1.0,
                        }));
                    }
                }
                Ok(None)
            }

            Target::Image { bytes, threshold } | Target::ImageRgb { bytes, threshold } => {
                let tpl = image::load_from_memory(bytes)?;
                let (tw, th) = tpl.dimensions();
                let best = if matches!(target, Target::ImageRgb { .. }) {
                    crate::vision_utils::match_template_core_rgb(full_img, &tpl, roi)?
                } else {
                    crate::vision_utils::match_template_core(full_img, &tpl, roi)?
                };
                let Some(best) = best else {
                    println!("[图像匹配] ❌ 搜索区域小于模板 {tw}x{th}，跳过 (阈值 {threshold})");
                    return Ok(None);
                };

                if best.score < *threshold {
                    println!(
                        "[图像匹配] ❌ 未命中: 相似度 {:.4} < 阈值 {threshold} | 最佳候选像素位置 ({},{})",
                        best.score, best.origin.0, best.origin.1
                    );
                    return Ok(None);
                }

                println!(
                    "[图像匹配] ✅ 命中: 相似度 {:.4} ≥ {threshold} | 像素位置 ({},{}) | 模板 {tw}x{th}",
                    best.score, best.origin.0, best.origin.1
                );

                let (tpl_w, tpl_h) = tpl.dimensions();
                Ok(Some(MatchResult {
                    rel_x: (best.origin.0 as f32 + tpl_w as f32 / 2.0) / win_w as f32,
                    rel_y: (best.origin.1 as f32 + tpl_h as f32 / 2.0) / win_h as f32,
                    score: best.score,
                }))
            }
        }
    }

    pub fn wait_any(
        &self,
        targets: &[(&Target, Roi)],
        timeout: Duration,
        interval: Duration,
    ) -> Result<Option<(usize, MatchResult)>> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            let frame = self.capture()?;
            for (idx, (target, roi)) in targets.iter().enumerate() {
                if let Some(hit) = self.find_in_image(&frame, target, *roi)? {
                    return Ok(Some((idx, hit)));
                }
            }
            thread::sleep(interval);
        }
        Ok(None)
    }

    /// 统一点击入口：根据当前 click_mode 自动路由到后台静默点击或 enigo 前台物理点击
    pub fn click(&mut self, rel_x: f32, rel_y: f32) -> Result<()> {
        match self.click_mode {
            ClickMode::Background => self.click_background(rel_x, rel_y),
            ClickMode::Foreground => self.click_foreground_enigo(rel_x, rel_y),
        }
    }

    /// 实现 A：enigo 物理鼠标模拟（通用兜底，需窗口在最前）
    pub fn click_foreground_enigo(&mut self, rel_x: f32, rel_y: f32) -> Result<()> {
        println!("click_foreground_enigo: {:?} {:?}", rel_x, rel_y);
        let win_x = self.window.x()?;
        let win_y = self.window.y()?;
        let win_w = self.window.width()? as f32;
        let win_h = self.window.height()? as f32;

        let screen_x = win_x + (win_w * rel_x) as i32;
        let screen_y = win_y + (win_h * rel_y) as i32;

        println!("click_foreground_enigo:   {:?} {:?}", screen_x, screen_y);
        self.enigo.move_mouse(screen_x, screen_y, Coordinate::Abs)?;
        thread::sleep(Duration::from_millis(50));
        self.enigo.button(Button::Left, Direction::Click)?;
        Ok(())
    }

    /// 实现 B：系统级后台点击（平台实现见 click_background 模块）
    pub fn click_background(&self, rel_x: f32, rel_y: f32) -> Result<()> {
        crate::click_background::run(&self.window, rel_x, rel_y)
    }
    /// 将当前绑定的窗口置顶并激活焦点（跨平台）
    pub fn focus(&self) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            use std::process::Command;
            let pid = self.window.pid()?;
            // 通过进程 PID 精准激活对应应用窗口（比按名字激活更准）
            let script = format!(
                "tell application \"System Events\" to set frontmost of the first process whose unix id is {} to true",
                pid
            );
            let output = Command::new("osascript").args(["-e", &script]).output()?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                return Err(anyhow!(
                    "窗口置顶失败 (osascript 退出码 {}): {} —— 请检查「系统设置 -> 隐私与安全性 -> 自动化」是否允许控制 System Events",
                    output.status.code().unwrap_or(-1),
                    stderr.trim()
                ));
            }
            println!("[focus] ✅ 已置顶窗口 (pid {pid})");
        }

        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{
                SW_RESTORE, SetForegroundWindow, ShowWindow,
            };

            let raw_hwnd = self.window.id()? as isize;
            let hwnd = HWND(raw_hwnd as *mut core::ffi::c_void);
            unsafe {
                // 如果窗口被最小化则先恢复，再置顶获取焦点
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }

        Ok(())
    }

    pub fn wait_and_click(&mut self, target: &Target, roi: Roi, timeout: Duration) -> Result<bool> {
        if let Some((_, hit)) =
            self.wait_any(&[(target, roi)], timeout, Duration::from_millis(600))?
        {
            self.click(hit.rel_x, hit.rel_y)?;
            return Ok(true);
        }
        Ok(false)
    }
}
