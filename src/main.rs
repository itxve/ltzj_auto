mod click_background;
mod gui;
mod vision;
mod vision_utils;

use anyhow::Result;
use std::{thread, time::Duration};
use vision::{ClickMode, Roi, Target, VisionBot};
mod tasks;
use std::env;

fn main() -> Result<()> {
    gui::run()?;
    Ok(())
}
