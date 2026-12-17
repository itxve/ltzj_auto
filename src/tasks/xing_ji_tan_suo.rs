use super::{BotTask, TaskReport};
use crate::{
    tasks::CommonActions,
    vision::{Roi, Target, VisionBot},
};
use anyhow::Result;
use oar_ocr::oarocr::{OAROCRBuilder, PpOcrV6Size};
use std::{thread, time::Duration};

pub struct XjTanSuoTask;

impl XjTanSuoTask {}

impl BotTask for XjTanSuoTask {
    fn id(&self) -> &'static str {
        "xing_ji_tan_suo"
    }

    fn name(&self) -> &'static str {
        "星际探索"
    }

    fn run(&self, bot: &mut VisionBot) -> Result<TaskReport> {
        bot.focus()?;

        println!("开始星际探索 run...");

        match bot.wait_and_click(
            &Target::Image {
                bytes: include_bytes!("../assets/xjts.png"),
                threshold: 0.85,
            },
            Roi::new(0.003, 0.545, 0.216, 0.681),
            Duration::from_secs(8),
        )? {
            false => {
                println!("未找到星际探索按钮");
            }
            _ => {}
        }

        // match bot.wait_and_click(
        //     &Target::Text("暂无奖励"),
        //     Roi::new(0.384, 0.587, 0.237, 0.047),
        //     Duration::from_secs(5),
        // )? {
        //     true => {
        //         if let true = CommonActions::close_tab(bot, Roi::new(0.863, 0.174, 0.080, 0.044))? {
        //             println!("关闭星际探索,回到首页");
        //         }
        //         return Ok(TaskReport {
        //             success_count: 0,
        //             message: format!("星际探索已完成,暂无奖励",),
        //         });
        //     }
        //     _ => {}
        // }

        // println!("右边领取...");
        // match bot.wait_and_click(
        //     &Target::Text("领取"),
        //     Roi::new(0.556, 0.823, 0.316, 0.059),
        //     Duration::from_millis(3500),
        // )? {
        //     false => {
        //         println!("未找到右边领取按钮");
        //     }
        //     _ => {}
        // }
        println!("快速探索...");
        match bot.wait_and_click(
            &Target::Text("快速探索"),
            Roi::new(0.139, 0.824, 0.313, 0.053),
            Duration::from_millis(3500),
        )? {
            false => {
                println!("未找到快速探索按钮");
            }
            _ => {}
        }
        thread::sleep(Duration::from_secs(5));

        CommonActions::linqu_jl_bt(bot, Duration::from_millis(2000))?;

        println!("[快速探索]开始领取...");

        loop {
            match bot.wait_and_click(
                &Target::Text("领取"),
                Roi::new(0.358, 0.690, 0.290, 0.048),
                Duration::from_millis(3500),
            )? {
                false => {
                    println!("[快速探索] :未找到领取按钮");
                    break;
                }
                _ => {}
            }
            thread::sleep(Duration::from_millis(1500));

            CommonActions::watch_ad_and_claim(bot)?;
        }

        Ok(TaskReport {
            success_count: 1,
            message: format!("星际探索完成",),
        })
    }
}

#[test]
fn test_xj_tan_suo_task() -> Result<()> {
    let full_img = image::open("screenshot.png")?;
    let ocr = OAROCRBuilder::pp_ocrv6(PpOcrV6Size::Small).build()?;
    crate::vision_utils::find_text_debug(
        &ocr,
        &full_img,
        "领取",
        Roi::new(0.343, 0.685, 0.331, 0.077),
        "xjts_linqu",
    )?;
    Ok(())
}
