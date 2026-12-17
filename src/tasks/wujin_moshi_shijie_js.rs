use super::{BotTask, TaskReport};
use crate::{
    tasks::CommonActions,
    vision::{Roi, Target, VisionBot},
};
use anyhow::Result;
use oar_ocr::oarocr::{OAROCRBuilder, PpOcrV6Size};
use std::{thread, time::Duration};

pub struct WujinShijieAutoTask;

impl WujinShijieAutoTask {}

impl BotTask for WujinShijieAutoTask {
    fn id(&self) -> &'static str {
        "wujin_moshi_shijie_js"
    }

    fn name(&self) -> &'static str {
        "世界模式自动出击"
    }

    fn run(&self, bot: &mut VisionBot) -> Result<TaskReport> {
        bot.focus()?;

        println!("开始世界模式自动出击 run...");

        if !bot.wait_and_click(
            &Target::Image {
                bytes: include_bytes!("../assets/wujin.png"),
                threshold: 0.85,
            },
            Roi::new(0.006, 0.870, 0.482, 0.127),
            Duration::from_secs(10),
        )? {
            println!("未找到无尽模式按钮");
        }

        if !bot.wait_and_click(
            &Target::Text("世界竞赛"),
            Roi::new(0.553, 0.921, 0.166, 0.030),
            Duration::from_secs(10),
        )? {
            println!("未找到世界竞赛按钮");
        }

        loop {
            //今日获得情况 （600/600）
            let today = bot.ocr_text(
                Roi::new(0.849, 0.263, 0.121, 0.028),
                3,
                Duration::from_millis(600),
            )?;

            println!("today:识别到的文本: {:?}", today);
            // filter 后要 collect 才能看到实际内容
            let today_matched: Vec<_> = today.iter().filter(|t| t.contains("600/600")).collect();

            // 判断今日是否已满（600/600）
            if !today_matched.is_empty() {
                println!("✅ 今日已满 600/600");
                break;
            }
            // 世界竞赛:参赛
            if !bot.wait_and_click(
                &Target::Text("参赛"),
                Roi::new(0.136, 0.538, 0.092, 0.036),
                Duration::from_secs(10),
            )? {
                println!("未找到无尽模式：世界竞赛[参赛]按钮");
            }

            // 外层 世界竞赛:出击 click 按钮，判断是否成功
            if !bot.wait_and_click(
                &Target::Text("出击"),
                Roi::new(0.432, 0.920, 0.133, 0.039),
                Duration::from_secs(10),
            )? {
                println!("未找到无尽模式：世界竞赛[出击]按钮");
            }

            // 外层 世界竞赛:匹配 click 按钮，判断是否成功
            if !bot.wait_and_click(
                &Target::Text("匹配"),
                Roi::new(0.571, 0.921, 0.124, 0.031),
                Duration::from_secs(10),
            )? {
                println!("未找到无尽模式：世界竞赛[匹配]按钮");
            }
            //PVP:匹配 等待死亡
            thread::sleep(Duration::from_secs(50));

            loop {
                println!("等待继续按钮...");
                // 世界竞赛:继续
                if !bot.wait_and_click(
                    &Target::Text("继续"),
                    Roi::new(0.432, 0.858, 0.142, 0.048),
                    Duration::from_secs(10),
                )? {
                    println!("未找到无尽模式：世界竞赛[继续]按钮");
                }

                if !bot.wait_and_click(
                    &Target::Text("返回"),
                    Roi::new(0.819, 0.942, 0.115, 0.031),
                    Duration::from_secs(10),
                )? {
                    println!("未找到无尽模式：世界竞赛[返回]按钮");
                } else {
                    break;
                }

                thread::sleep(Duration::from_secs(3));
            }
            thread::sleep(Duration::from_secs(3));
        }
        CommonActions::home_bt(bot, Duration::from_secs(5))?;

        Ok(TaskReport {
            success_count: 1,
            message: format!("无尽模式自动出击完成",),
        })
    }
}

#[cfg(test)]
#[test]
fn test_wujin_moshi_cj_task() -> Result<()> {
    let full_img = image::open("screenshot.png")?;

    let ocr = OAROCRBuilder::pp_ocrv6(PpOcrV6Size::Small).build()?;
    crate::vision_utils::find_text_debug(
        &ocr,
        &full_img,
        "继续",
        Roi::new(0.849, 0.263, 0.121, 0.028),
        "continue",
    )?;
    Ok(())
}
