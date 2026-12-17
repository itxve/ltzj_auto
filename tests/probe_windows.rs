#[test]
fn probe_window_geometry() -> anyhow::Result<()> {
    for w in xcap::Window::all()? {
        println!(
            "app={:?} title={:?} x={} y={} w={} h={} minimized={}",
            w.app_name(), w.title(), w.x()?, w.y()?, w.width()?, w.height()?,
            w.is_minimized().unwrap_or(true)
        );
    }
    Ok(())
}
