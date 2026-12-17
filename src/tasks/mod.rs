pub mod store_free_ads;
pub mod wujin_moshi_haoyou_js;
pub mod wujin_moshi_shijie_js;
pub mod xing_ji_tan_suo;

use crate::vision::{Roi, Target, VisionBot};
use anyhow::{Result, anyhow};
use std::time::Duration;

/// 单个任务的执行结果报告
#[derive(Debug, Default)]
pub struct TaskReport {
    pub success_count: u32,
    pub message: String,
}

/// 所有独立任务必须实现的统一标准接口
pub trait BotTask {
    /// 任务唯一标识符（用于命令行参数或前端页面按钮绑定，如 "store_free_ads"）
    fn id(&self) -> &'static str;
    /// 任务中文显示名称（用于日志和界面展示）
    fn name(&self) -> &'static str;
    /// 执行该套任务的完整逻辑
    fn run(&self, bot: &mut VisionBot) -> Result<TaskReport>;
}

/// 跨任务通用的原子操作（避免在每个任务文件里重复写“看广告->关闭->领取”）
pub struct CommonActions;

impl CommonActions {
    /// 观看一次激励广告并完成关闭与领奖
    pub fn watch_ad_and_claim(bot: &mut VisionBot) -> Result<bool> {
        let ad_reward_tip_roi = Roi::new(0.0, 0.08, 0.60, 0.12); // 顶部 "已获得奖励"
        let ad_close_btn_roi = Roi::new(0.65, 0.08, 0.35, 0.12); // 右上角 "关闭"
        let claim_btn_roi = Roi::new(0.328, 0.824, 0.349, 0.061); // 结算弹窗底部 "领取"

        println!("    [通用动作] 等待广告播放完成（监测「已获得奖励」）...");
        let got_reward = bot.wait_any(
            &[(&Target::Text("已获得奖励"), ad_reward_tip_roi)],
            Duration::from_secs(45),
            Duration::from_millis(800),
        )?;

        if got_reward.is_none() {
            println!("    [警告] 等待「已获得奖励」超时，尝试直接检查关闭/领取...");
        }

        if let Some((_, close_hit)) = bot.wait_any(
            &[(&Target::Text("关闭"), ad_close_btn_roi)],
            Duration::from_secs(5),
            Duration::from_millis(500),
        )? {
            bot.click(close_hit.rel_x, close_hit.rel_y)?;
            println!("    [通用动作] 已点击右上角「关闭」");
        }

        if let Some((_, claim_hit)) = bot.wait_any(
            &[(&Target::Text("领取"), claim_btn_roi)],
            Duration::from_secs(10),
            Duration::from_millis(600),
        )? {
            println!("    [通用动作] 等待底部「领取」按钮...");
            bot.click(claim_hit.rel_x, claim_hit.rel_y)?;
            println!("    [通用动作] 已点击底部「领取」");
            return Ok(true);
        }

        Ok(false)
    }

    pub fn close_tab(bot: &mut VisionBot, close_roi: Roi) -> Result<bool> {
        let close_icon = Target::Image {
            bytes: include_bytes!("../assets/close.png"),
            threshold: 0.85,
        };
        let close_pos = bot.wait_and_click(&close_icon, close_roi, Duration::from_secs(400))?;
        return Ok(close_pos);
    }

    pub fn linqu_jl_bt(bot: &mut VisionBot, timeout: Duration) -> Result<bool> {
        let close_pos = bot.wait_and_click(
            &Target::Text("领取"),
            Roi::new(0.328, 0.824, 0.349, 0.061),
            timeout,
        )?;
        return Ok(close_pos);
    }

    pub fn home_bt(bot: &mut VisionBot, timeout: Duration) -> Result<bool> {
        println!("点击首页按钮...");
        let home_pos = bot.wait_and_click(
            &Target::Image {
                bytes: include_bytes!("../assets/home.png"),
                threshold: 0.85,
            },
            Roi::new(0.024, 0.120, 0.115, 0.069),
            timeout,
        )?;
        if home_pos {
            println!("点击首页按钮成功");
        } else {
            println!("未找到首页按钮");
        }
        return Ok(home_pos);
    }
}

/// 获取所有已注册的任务清单（方便遍历展示或按 ID 调度）
pub fn all_tasks() -> Vec<Box<dyn BotTask>> {
    vec![
        Box::new(store_free_ads::StoreFreeAdsTask),
        // 以后每写完一套新任务，只需在这里追加一行：
        // Box::new(daily_quest::DailyQuestTask),
        Box::new(xing_ji_tan_suo::XjTanSuoTask),
        Box::new(wujin_moshi_haoyou_js::WujinHaoyouAutoTask),
        Box::new(wujin_moshi_shijie_js::WujinShijieAutoTask),
    ]
}

/// 根据任务 ID 查找并运行指定的一套任务
pub fn run_task_by_id(bot: &mut VisionBot, task_id: &str) -> Result<TaskReport> {
    let task = all_tasks()
        .into_iter()
        .find(|t| t.id() == task_id)
        .ok_or_else(|| anyhow!("未找到 ID 为「{}」的任务", task_id))?;

    println!("==========================================");
    println!("开始执行任务: [{}] ({})", task.name(), task.id());
    println!("==========================================");

    let report = task.run(bot)?;
    println!("任务 [{}] 完成: {}", task.name(), report.message);
    Ok(report)
}
