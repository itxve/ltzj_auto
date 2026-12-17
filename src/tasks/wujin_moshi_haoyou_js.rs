use super::{BotTask, TaskReport};
use crate::{
    tasks::CommonActions,
    vision::{Roi, Target, VisionBot},
};
use anyhow::Result;
use oar_ocr::oarocr::{OAROCRBuilder, PpOcrV6Size};
use std::{thread, time::Duration};

pub struct WujinHaoyouAutoTask;

impl WujinHaoyouAutoTask {}

impl BotTask for WujinHaoyouAutoTask {
    fn id(&self) -> &'static str {
        "wujin_moshi_cj"
    }

    fn name(&self) -> &'static str {
        "无尽模式自动出击"
    }

    fn run(&self, bot: &mut VisionBot) -> Result<TaskReport> {
        bot.focus()?;
        println!("开始无尽模式自动出击 run...");

        // 无尽模式： 0.006, 0.870, 0.488, 0.996 width: 0.482 height: 0.127 size: (0.482x0.127)
        //闯关模式 : 0.497, 0.873, 0.991, 0.996 width: 0.494 height: 0.123 size: (0.494x0.123)

        if !bot.wait_and_click(
            &Target::Image {
                bytes: include_bytes!("../assets/wujin.png"),
                threshold: 0.85,
            },
            Roi::new(0.006, 0.870, 0.482, 0.127),
            Duration::from_secs(5),
        )? {
            println!("未找到无尽模式按钮");
        }

        let mut count = 0;
        loop {
            count += 1;
            if count > 30 {
                break;
            }
            if !bot.wait_and_click(
                &Target::Text("好友竞赛"),
                Roi::new(0.278, 0.915, 0.172, 0.042),
                Duration::from_secs(5),
            )? {
                println!("未找到好友竞赛按钮");
            }
            // //普通宝箱获取情况
            // let putong = bot.ocr_text(
            //     Roi::new(0.080, 0.206, 0.086, 0.027),
            //     3,
            //     Duration::from_millis(600),
            // )?;
            // println!("putong:识别到的文本: {:?}", putong);
            // // filter 后要 collect 才能看到实际内容
            // let putong_matched: Vec<_> = putong.iter().filter(|t| t.contains("20/20")).collect();

            // //角色卡片宝箱获取情况
            // let jues = bot.ocr_text(
            //     Roi::new(0.260, 0.206, 0.077, 0.025),
            //     3,
            //     Duration::from_millis(600),
            // )?;
            // println!("jues:识别到的文本: {:?}", jues);
            // // filter 后要 collect 才能看到实际内容
            // let jues_matched: Vec<_> = jues.iter().filter(|t| t.contains("5/5")).collect();

            // // 判断普通宝箱是否已满（20/20）,判断角色卡片宝箱是否已满（5/5）
            // if !putong_matched.is_empty() && !jues_matched.is_empty() {
            //     println!("✅ 普通宝箱已满 20/20  ✅ 角色卡片宝箱已满 5/5");
            //     break;
            // }

            // 外层 出击 click 按钮，判断是否成功
            if !bot.wait_and_click(
                &Target::Text("出击"),
                Roi::new(0.432, 0.920, 0.133, 0.039),
                Duration::from_secs(5),
            )? {
                println!("未找到无尽模式[出击 1]按钮");
            }

            // 外层 出击 click 按钮，判断是否成功
            if !bot.wait_and_click(
                &Target::Text("出击"),
                Roi::new(0.571, 0.921, 0.124, 0.031),
                Duration::from_secs(5),
            )? {
                println!("未找到无尽模式[出击 2]按钮");
            }
            //点击暂停 快速结束刷宝箱 (飞30s后快速领取)
            thread::sleep(Duration::from_secs(50));
            println!("快速结束  点击暂停...");
            if !bot.wait_and_click(
                &Target::Image {
                    bytes: include_bytes!("../assets/stop.png"),
                    threshold: 0.85,
                },
                Roi::new(0.041, 0.081, 0.059, 0.022),
                Duration::from_secs(5),
            )? {
                println!("未找到无尽模式[暂停||]按钮");
            }

            if !bot.wait_and_click(
                &Target::Image {
                    bytes: include_bytes!("../assets/stop.png"),
                    threshold: 0.85,
                },
                Roi::new(0.041, 0.081, 0.059, 0.022),
                Duration::from_secs(5),
            )? {
                println!("未找到无尽模式[暂停||]按钮");
            }

            // 立即结算
            if !bot.wait_and_click(
                &Target::Text("立即结算"),
                Roi::new(0.071, 0.488, 0.172, 0.031),
                Duration::from_secs(5),
            )? {
                println!("未找到无尽模式[立即结算]按钮");
            }

            // 立即结算：确认
            if !bot.wait_and_click(
                &Target::Text("确认"),
                Roi::new(0.627, 0.585, 0.133, 0.041),
                Duration::from_secs(5),
            )? {
                println!("未找到无尽模式[立即结算：确认]按钮");
            }

            // 领取
            if !bot.wait_and_click(
                &Target::Text("领取"),
                Roi::new(0.426, 0.832, 0.139, 0.047),
                Duration::from_secs(10),
            )? {
                println!("未找到无尽模式[领取]按钮");
            }
            //继续
            if !bot.wait_and_click(
                &Target::Text("继续"),
                Roi::new(0.426, 0.856, 0.163, 0.052),
                Duration::from_secs(10),
            )? {
                println!("未找到无尽模式[继续]按钮");
            }
            thread::sleep(Duration::from_millis(1500));
        }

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
    let tpl_img = image::open("src/assets/stop.png")?;
    let roi = Roi::new(0.041, 0.081, 0.059, 0.022);

    crate::vision_utils::match_template_debug(&full_img, &tpl_img, roi, 0.85, "jinribaoxiang");
    Ok(())
}
