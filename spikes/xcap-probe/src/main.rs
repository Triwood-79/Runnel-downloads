use std::time::Instant;
use xcap::image::GenericImageView;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let monitors = xcap::Monitor::all()?;
    let mut results = Vec::new();
    for monitor in monitors {
        let (width, height) = (monitor.width()?, monitor.height()?);
        if width as u64 * height as u64 > 32_000_000 { return Err("Monitor exceeds capture memory budget".into()); }
        let started = Instant::now();
        let image = monitor.capture_image()?;
        let capture_ms = started.elapsed().as_millis();
        if image.dimensions() != (width, height) { return Err("Monitor metadata and pixel dimensions disagree".into()); }
        let crop = image.view(0, 0, width.min(200), height.min(120));
        if crop.width() != width.min(200) { return Err("Crop geometry mismatch".into()); }
        results.push(serde_json::json!({"x":monitor.x()?,"y":monitor.y()?,"width":width,"height":height,"scale":monitor.scale_factor()?,"capturedDimensionsMatch":true,"captureMilliseconds":capture_ms}));
        drop(image);
    }
    println!("{}",serde_json::json!({"scope":"Local xcap capture in memory; only monitor metadata, dimensions and elapsed time; no pixels inspected/output/saved","monitors":results}));
    Ok(())
}