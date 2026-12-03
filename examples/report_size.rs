//! A chart sized for a report (#527): 16 cm × 7.5 cm, as it is placed in a
//! document. Laid out in points, so the text is at its printed size (11 pt
//! base) in the SVG (`width="16cm"`) and in the 300 dpi PNG alike.
//!
//! Run with: `cargo run --example report_size`
//! Writes `assets/gallery/report-16cm.svg` and `assets/gallery/report-16cm-300dpi.png`.

use ggplot_rs::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // monthly orders of two channels
    let (mut m, mut v, mut c) = (Vec::new(), Vec::new(), Vec::new());
    for month in 1..=12 {
        let t = (month - 1) as f64;
        for (channel, base, slope) in [("Web", 120.0, 9.0), ("Store", 160.0, -2.5)] {
            m.push(Value::Float(month as f64));
            v.push(Value::Float(base + slope * t + 12.0 * (t * 0.9).sin()));
            c.push(Value::Str(channel.into()));
        }
    }
    let plot = || {
        GGPlot::new(vec![
            ("month".into(), m.clone()),
            ("orders".into(), v.clone()),
            ("channel".into(), c.clone()),
        ])
        .aes(Aes::new().x("month").y("orders").color("channel"))
        .geom_line()
        .title("Orders by channel")
    };
    std::fs::create_dir_all("assets/gallery")?;
    let size = PhysicalSize::new(Length::cm(16.0), Length::cm(7.5)).with_dpi(300.0);
    plot().save_sized("assets/gallery/report-16cm.svg", &size)?;
    plot().save_sized("assets/gallery/report-16cm-300dpi.png", &size)?;
    println!("wrote assets/gallery/report-16cm.svg and report-16cm-300dpi.png");
    Ok(())
}
