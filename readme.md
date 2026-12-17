# ltzj_auto

雷霆战机手游窗口自动化助手（Rust）。窗口识别 → 截图 → OCR / 模板匹配 → 点击，全链路本地运行，附 egui 图形界面。

## 功能特性

- **窗口绑定**：按标题/进程名关键字匹配窗口，排除自身窗口，截图走 xcap
- **识别**：PaddleOCR 文字识别（oar-ocr，模型自动下载）；图像模板匹配（imageproc，支持灰度/RGB 通道）
- **点击**：前台物理点击（enigo）或后台静默点击（macOS CGEvent / Windows PostMessageW）
- **GUI**：任务按钮一键执行、实时日志面板、前台模式自动置顶/最小化防抢焦点
- **CLI**：本地直跑单个任务
- **调试可视化**：模板匹配/OCR 每步落盘标注图，一眼定位匹配错位、阈值问题

## 环境要求

- Rust 2024 edition
- macOS：需授权 `屏幕录制`、`辅助功能`（后台点击）、`自动化`（前台置顶）；连接窗口时自动预检并提示
- Windows：无需额外权限

## 快速开始

```bash
cargo run                #
```

任务 id 写错时 CLI 会列出所有可用任务。

## 内置任务

| 任务 id                 | 说明                |
| ----------------------- | ------------------- |
| `store_free_ads`        | 商城免费(N)广告全清 |
| `xing_ji_tan_suo`       | 星际探索            |
| `wujin_moshi_cj`        | 无尽模式自动出击    |
| `wujin_moshi_shijie_js` | 世界模式自动出击    |

任务在 GUI 中自动出现在按钮区，无需注册界面代码。

## 开发新任务

在 `src/tasks/` 新建文件并实现 `Task` trait，加入 `all_tasks()` 即可：

```rust
impl Task for MyTask {
    fn id(&self) -> &'static str { "my_task" }
    fn name(&self) -> &'static str { "我的任务" }
    fn run(&self, bot: &mut VisionBot) -> Result<TaskReport> {
        // 等待图片出现并点击（轮询 + 模板匹配）
        bot.wait_and_click(
            &Target::Image { bytes: include_bytes!("../assets/my_btn.png"), threshold: 0.85 },
            Roi::new(0.337, 0.682, 0.331, 0.077),
            Duration::from_secs(10),
        )?;
        Ok(TaskReport { message: "完成".into() })
    }
}
```

常用能力：

```rust
bot.capture()                                  // 截图（落盘 screenshot.png）
bot.ocr_text(roi, 3, Duration::from_millis(400))? // OCR 该区域全部文本（自动重试）
bot.wait_any(&[(&target, roi)], timeout, interval) // 等待任一目标出现
bot.click(rel_x, rel_y)                        // 按当前模式点击归一化坐标
```

`Target::Image`（灰度）与 `Target::ImageRgb`（彩色，约 3 倍耗时，颜色是关键区分依据时用）。

## ROI 标定

`Roi::new(x, y, w, h)` 使用 `0.0 ~ 1.0` 归一化比例，与窗口分辨率无关；也提供 `Roi::from_744x1408(px, py, pw, ph)` 像素便捷构造。

用 [bbox 标定工具](https://wsmlby.github.io/webtools/bbox.html) 对 `bot.save_screenshot()` 导出的原图框选，按下图从 **Relative** 一行取值（前 2 个值是起点 `(x, y)`，`width/height` 对应比例是 `(w, h)`）：

![RIO取值说明](./RIO取值说明.png)

```rust
// 对应上图：Roi::new(0.337, 0.682, 0.331, 0.077)
```

要点（详见 [docs/ROI标定指南.md](./docs/ROI标定指南.md)）：

- 必须用 `save_screenshot()` 导出的原图标定，不要用系统截图（DPI 不一致）
- 框选四周留 `10~20px`（约 `0.02`）安全边距
- 模板小图尺寸必须**严格小于** Roi 区域
- 目标贴近窗口底边时内收至 `0.985` 以内

## 调试

模板匹配/OCR 出问题时用 `src/vision_utils.rs` 的调试接口，产物按标签落盘 `debug/<标签>/`：

```rust
// 模板匹配：step1 模板图 / step2 搜索区域 / step4 红框绿十字标注结果
vision_utils::match_template_debug(&frame, &tpl, roi, 0.85, "xjts")?;
// OCR：打印全部识别文本，绿框命中 / 灰框其他
bot.find_text_debug(&frame, "领取", roi, "linqu")?;
```

相似度长期低于 1.0 说明模板过期（窗口缩放/画面变化），重新从当前截图裁剪模板即可。

## 架构

| 模块                | 职责                                                   |
| ------------------- | ------------------------------------------------------ |
| `main.rs`           | 入口：无参数/gui → GUI；参数 → CLI 直跑任务            |
| `vision.rs`         | `VisionBot`：窗口绑定、截图、OCR、模板匹配、点击、焦点 |
| `vision_utils.rs`   | 匹配核心 + 调试可视化（无副作用，纯函数）              |
| `click_background/` | 后台点击平台实现（macos/windows，模块只负责路由）      |
| `gui/`              | egui 界面；worker 线程独占 VisionBot，通道通信         |
| `tasks/`            | `Task` trait 与具体任务，一个任务一个文件              |
| `assets/`           | 模板小图                                               |

GUI 并发模型：UI 线程只渲染；worker 线程独占 `VisionBot`，`Cmd`/`Status` 两个 mpsc 通道通信，任务执行时按钮自动禁用，stdout 被劫持进日志面板。
