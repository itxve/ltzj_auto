mod click_background;
mod gui;
mod vision;
mod vision_utils;
use anyhow::Result;
mod tasks;
fn main() -> Result<()> {
    gui::run()?;
    Ok(())
}
