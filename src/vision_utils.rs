//! 模板匹配的调试可视化公共模块：
//! 任何模块排查"模板为什么匹配不上"时，调用 [`match_template_debug`] 即可，
//! 每一步中间产物会落盘到 `debug/<label>/` 目录并打印日志。

use anyhow::{Result, bail};
use image::{DynamicImage, GenericImageView, GrayImage};
use imageproc::template_matching::{MatchTemplateMethod, find_extremes, match_template};
use oar_ocr::prelude::*;
use std::fs;

use crate::vision::{MatchResult, Roi};

/// 最佳候选信息（无论是否过阈值都返回）
#[derive(Debug, Clone, Copy)]
pub struct BestCandidate {
    pub score: f32,
    /// 模板左上角在全图中的像素坐标
    pub origin: (u32, u32),
}

/// 一次调试匹配的完整报告
#[derive(Debug, Clone, Copy)]
pub struct TemplateDebugReport {
    /// 过阈值判定后的命中结果（与 VisionBot::match_template_in_image 行为一致）
    pub hit: Option<MatchResult>,
    /// 全图最高相似度（未命中时用于看"差多少"）
    pub best_score: f32,
    /// 最佳候选的模板左上角全图像素坐标
    pub best_origin: (u32, u32),
}

/// OCR 文字查找的调试报告
#[derive(Debug, Clone)]
pub struct TextDebugReport {
    /// 包含关键字的结果（与 VisionBot::find_all_texts 的命中定义一致）
    pub hits: Vec<(String, MatchResult)>,
    /// OCR 识别出的全部文字及中心点（排查"识别成了什么"用）
    pub all_texts: Vec<(String, MatchResult)>,
}

/// 纯匹配核心：无日志、无 IO，返回 ROI 内相似度最高的候选位置
pub fn match_template_core(
    full_img: &DynamicImage,
    tpl_img: &DynamicImage,
    roi: Roi,
) -> Result<Option<BestCandidate>> {
    let (win_w, win_h) = full_img.dimensions();
    let crop_x = (win_w as f32 * roi.x) as u32;
    let crop_y = (win_h as f32 * roi.y) as u32;

    let sub_img = roi.crop_image(full_img)?;
    let bg_gray: GrayImage = sub_img.to_luma8();
    let tpl_gray: GrayImage = tpl_img.to_luma8();
    let (tpl_w, tpl_h) = tpl_gray.dimensions();

    if bg_gray.width() < tpl_w || bg_gray.height() < tpl_h {
        return Ok(None);
    }

    let res = match_template(
        &bg_gray,
        &tpl_gray,
        MatchTemplateMethod::CrossCorrelationNormalized,
    );
    let extremes = find_extremes(&res);

    Ok(Some(BestCandidate {
        score: extremes.max_value,
        origin: (
            crop_x + extremes.max_value_location.0,
            crop_y + extremes.max_value_location.1,
        ),
    }))
}

/// 提取 RGB 图的单一颜色通道为灰度图（用于分通道匹配）
fn rgb_channel_to_gray(rgb: &image::RgbImage, ch: usize) -> GrayImage {
    let (w, h) = rgb.dimensions();
    let mut out = GrayImage::new(w, h);
    for (x, y, p) in rgb.enumerate_pixels() {
        out.put_pixel(x, y, image::Luma([p.0[ch]]));
    }
    out
}

/// RGB 三通道模板匹配核心：R/G/B 每个通道分别做归一化互相关后取平均（满分仍为 1.0），
/// 对颜色敏感的目标用这个（灰度化会把红/绿等不同颜色变成相近亮度）
pub fn match_template_core_rgb(
    full_img: &DynamicImage,
    tpl_img: &DynamicImage,
    roi: Roi,
) -> Result<Option<BestCandidate>> {
    let (win_w, win_h) = full_img.dimensions();
    let crop_x = (win_w as f32 * roi.x) as u32;
    let crop_y = (win_h as f32 * roi.y) as u32;

    let sub_img = roi.crop_image(full_img)?;
    let bg_rgb = sub_img.to_rgb8();
    let tpl_rgb = tpl_img.to_rgb8();
    let (tpl_w, tpl_h) = tpl_rgb.dimensions();

    if bg_rgb.width() < tpl_w || bg_rgb.height() < tpl_h {
        return Ok(None);
    }

    // 三通道结果图累加
    let res_w = bg_rgb.width() - tpl_w + 1;
    let res_h = bg_rgb.height() - tpl_h + 1;
    let mut acc = image::ImageBuffer::<image::Luma<f32>, Vec<f32>>::from_pixel(
        res_w,
        res_h,
        image::Luma([0.0_f32]),
    );
    for ch in 0..3 {
        let res = match_template(
            &rgb_channel_to_gray(&bg_rgb, ch),
            &rgb_channel_to_gray(&tpl_rgb, ch),
            MatchTemplateMethod::CrossCorrelationNormalized,
        );
        for (x, y, p) in res.enumerate_pixels() {
            acc.get_pixel_mut(x, y).0[0] += p.0[0];
        }
    }

    // 取平均，保持与灰度版相同的量纲（1.0 = 完全匹配）
    for p in acc.pixels_mut() {
        p.0[0] /= 3.0;
    }
    let extremes = find_extremes(&acc);

    Ok(Some(BestCandidate {
        score: extremes.max_value,
        origin: (
            crop_x + extremes.max_value_location.0,
            crop_y + extremes.max_value_location.1,
        ),
    }))
}

/// 带日志 + 可视化产物的调试匹配，每步落盘：
/// - `step1_模板.png`：参与匹配的模板图
/// - `step2_搜索区域.png`：按 ROI 裁剪出的搜索区域
/// - `step4_匹配结果.png`：大图上标注红框（模板位置）与绿十字（中心点）
pub fn match_template_debug(
    full_img: &DynamicImage,
    tpl_img: &DynamicImage,
    roi: Roi,
    threshold: f32,
    label: &str,
) -> Result<TemplateDebugReport> {
    let dir = format!("debug/{label}");
    fs::create_dir_all(&dir)?;

    // ===== 步骤 1：大图与模板 =====
    let (fw, fh) = full_img.dimensions();
    let (tw, th) = tpl_img.dimensions();
    println!("[模板调试:{label}] 大图 {fw}x{fh} | 模板 {tw}x{th} | 阈值 {threshold}");
    tpl_img.save(format!("{dir}/step1_模板.png"))?;

    // ===== 步骤 2：裁剪搜索区域 =====
    let crop_x = (fw as f32 * roi.x) as u32;
    let crop_y = (fh as f32 * roi.y) as u32;
    let sub_img = roi.crop_image(full_img)?;
    println!(
        "[模板调试:{label}] 搜索区域: 比例({:.3},{:.3},{:.3},{:.3}) -> 像素偏移({crop_x},{crop_y}), 尺寸 {}x{}",
        roi.x,
        roi.y,
        roi.w,
        roi.h,
        sub_img.width(),
        sub_img.height()
    );
    sub_img.save(format!("{dir}/step2_搜索区域.png"))?;

    // ===== 步骤 3：匹配 =====
    let Some(best) = match_template_core(full_img, tpl_img, roi)? else {
        bail!(
            "[模板调试:{label}] 搜索区域 {}x{} 小于模板 {tw}x{th}，无法匹配",
            sub_img.width(),
            sub_img.height()
        );
    };
    println!(
        "[模板调试:{label}] 最佳候选: 相似度 {:.4} | 全图像素位置 ({},{})",
        best.score, best.origin.0, best.origin.1
    );

    // ===== 步骤 4：标注结果图 =====
    let (box_x, box_y) = best.origin;
    let mut annotated = full_img.to_rgb8();
    let rect = imageproc::rect::Rect::at(box_x as i32, box_y as i32)
        .of_size(tw.min(fw - box_x), th.min(fh - box_y));
    imageproc::drawing::draw_hollow_rect_mut(&mut annotated, rect, image::Rgb([255, 0, 0]));
    imageproc::drawing::draw_cross_mut(
        &mut annotated,
        image::Rgb([0, 255, 0]),
        (box_x + tw / 2) as i32,
        (box_y + th / 2) as i32,
    );
    let out_path = format!("{dir}/step4_匹配结果.png");
    DynamicImage::ImageRgb8(annotated).save(&out_path)?;
    println!("[模板调试:{label}] 标注图已保存: {out_path} (红框=模板区域, 绿十字=中心点)");

    // ===== 步骤 5：阈值判定 =====
    let hit = if best.score >= threshold {
        let center = MatchResult {
            rel_x: (box_x as f32 + tw as f32 / 2.0) / fw as f32,
            rel_y: (box_y as f32 + th as f32 / 2.0) / fh as f32,
            score: best.score,
        };
        println!(
            "[模板调试:{label}] ✅ 匹配命中: 归一化中心 ({:.4}, {:.4})",
            center.rel_x, center.rel_y
        );
        Some(center)
    } else {
        println!(
            "[模板调试:{label}] ❌ 低于阈值未命中 ({:.4} < {threshold})，请查看 {dir}/ 目录图片排查",
            best.score
        );
        None
    };

    Ok(TemplateDebugReport {
        hit,
        best_score: best.score,
        best_origin: best.origin,
    })
}

/// OCR 文字查找的调试版：排查"为什么找不到某段文字"时用，每步落盘：
/// - `step2_搜索区域.png`：送入 OCR 的裁剪图
/// - `step4_文字标注.png`：全图上标注识别框（绿色=命中关键字，灰色=其他文字）
pub fn find_text_debug(
    ocr: &OAROCR,
    full_img: &DynamicImage,
    keyword: &str,
    roi: Roi,
    label: &str,
) -> Result<TextDebugReport> {
    let dir = format!("debug/{label}");
    fs::create_dir_all(&dir)?;

    // ===== 步骤 1：裁剪搜索区域 =====
    let (fw, fh) = full_img.dimensions();
    let crop_x = (fw as f32 * roi.x) as u32;
    let crop_y = (fh as f32 * roi.y) as u32;
    let crop_w = ((fw as f32 * roi.w) as u32).min(fw.saturating_sub(crop_x));
    let crop_h = ((fh as f32 * roi.h) as u32).min(fh.saturating_sub(crop_y));
    if crop_w == 0 || crop_h == 0 {
        bail!("[OCR调试:{label}] 搜索区域尺寸为 0，Roi 越界: {roi:?}");
    }
    let sub_img = full_img.crop_imm(crop_x, crop_y, crop_w, crop_h);
    println!(
        "[OCR调试:{label}] 关键字 \"{keyword}\" | 搜索区域: 像素偏移({crop_x},{crop_y}), 尺寸 {crop_w}x{crop_h}"
    );
    sub_img.save(format!("{dir}/step2_搜索区域.png"))?;

    // ===== 步骤 2：OCR 识别并逐条打印 =====
    let pages = ocr.predict(vec![sub_img.to_rgb8()])?;
    let mut report = TextDebugReport {
        hits: Vec::new(),
        all_texts: Vec::new(),
    };
    let mut annotated = full_img.to_rgb8();

    let Some(page) = pages.first() else {
        println!("[OCR调试:{label}] ❌ OCR 无返回页面");
        return Ok(report);
    };
    println!(
        "[OCR调试:{label}] 识别出 {} 个文字区域:",
        page.text_regions.len()
    );

    for region in &page.text_regions {
        let Some(raw) = region.text.as_deref() else {
            continue;
        };
        let text = raw.trim();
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
        let rel_x = (crop_x as f32 + (min_x + max_x) / 2.0) / fw as f32;
        let rel_y = (crop_y as f32 + (min_y + max_y) / 2.0) / fh as f32;
        let center = MatchResult {
            rel_x,
            rel_y,
            score: 1.0,
        };
        let hit = text.contains(keyword);
        println!(
            "  {} \"{}\" @ 像素({:.0},{:.0}) | 归一化({:.4},{:.4})",
            if hit { "✅" } else { "  " },
            text,
            crop_x as f32 + (min_x + max_x) / 2.0,
            crop_y as f32 + (min_y + max_y) / 2.0,
            rel_x,
            rel_y
        );
        report.all_texts.push((text.to_string(), center));
        if hit {
            report.hits.push((text.to_string(), center));
        }

        // 标注识别框：绿色=命中关键字，灰色=其他
        let color = if hit {
            image::Rgb([0, 255, 0])
        } else {
            image::Rgb([128, 128, 128])
        };
        let quad = [
            (crop_x as f32 + pts[0].x, crop_y as f32 + pts[0].y),
            (
                crop_x as f32 + pts[1 % pts.len()].x,
                crop_y as f32 + pts[1 % pts.len()].y,
            ),
            (
                crop_x as f32 + pts[2 % pts.len()].x,
                crop_y as f32 + pts[2 % pts.len()].y,
            ),
            (
                crop_x as f32 + pts[3 % pts.len()].x,
                crop_y as f32 + pts[3 % pts.len()].y,
            ),
        ];
        for i in 0..4 {
            let (x1, y1) = quad[i];
            let (x2, y2) = quad[(i + 1) % 4];
            imageproc::drawing::draw_line_segment_mut(&mut annotated, (x1, y1), (x2, y2), color);
        }
    }

    // ===== 步骤 3：标注图落盘 =====
    let out_path = format!("{dir}/step4_文字标注.png");
    DynamicImage::ImageRgb8(annotated).save(&out_path)?;
    println!(
        "[OCR调试:{label}] 标注图已保存: {out_path} (绿框=命中 \"{keyword}\", 灰框=其他文字), 命中 {} 条",
        report.hits.len()
    );

    Ok(report)
}
