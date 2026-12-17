use super::{BotTask, CommonActions, TaskReport};
use crate::vision::{Roi, Target, VisionBot};
use anyhow::Result;
use std::{thread, time::Duration};

pub struct StoreFreeAdsTask;

impl StoreFreeAdsTask {
    fn parse_remaining_count(text: &str) -> u32 {
        let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            1
        } else {
            digits.parse::<u32>().unwrap_or(1)
        }
    }
}

impl BotTask for StoreFreeAdsTask {
    fn id(&self) -> &'static str {
        "store_free_ads"
    }

    fn name(&self) -> &'static str {
        "商城免费(N)广告全清"
    }

    fn run(&self, bot: &mut VisionBot) -> Result<TaskReport> {
        bot.focus()?;
        let shop = Roi::new(0.006, 0.210, 0.160, 0.080);
        match bot.wait_and_click(&Target::Text("商城"), shop, Duration::from_millis(1500))? {
            false => {
                println!("未找到商城按钮");
            }
            _ => {}
        };
        thread::sleep(Duration::from_millis(1500));

        let free_cards_roi = Roi::new(0.006, 0.648, 0.999, 0.203);
        let mut round = 1;
        let mut claimed = 0;

        loop {
            println!("\n--- 第 {} 轮扫描「免费资源」 ---", round);
            let free_items = bot.find_all_texts("免费", free_cards_roi)?;

            let available: Vec<_> = free_items
                .into_iter()
                .filter(|(text, _)| Self::parse_remaining_count(text) > 0)
                .collect();

            if available.is_empty() {
                break;
            }

            let (target_text, target_hit) = &available[0];
            println!(
                ">>> 发现「{}」({:.3}, {:.3})，点击进入广告...",
                target_text, target_hit.rel_x, target_hit.rel_y
            );
            bot.click(target_hit.rel_x, target_hit.rel_y)?;

            if CommonActions::watch_ad_and_claim(bot)? {
                claimed += 1;
            }

            thread::sleep(Duration::from_millis(1500));
            round += 1;
        }

        println!("点击首页按钮...");
        match bot.wait_and_click(
            &Target::Image {
                bytes: include_bytes!("../assets/home.png"),
                threshold: 0.85,
            },
            Roi::new(0.024, 0.120, 0.115, 0.069),
            Duration::from_millis(1500),
        )? {
            false => {
                println!("未找到首页按钮");
            }
            _ => {}
        };

        Ok(TaskReport {
            success_count: claimed,
            message: format!("共领取 {} 次免费资源奖励", claimed),
        })
    }
}
