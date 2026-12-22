// No console window on Windows; macOS and Linux are unaffected.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod data;
mod engine;
mod expr;
mod figure;
mod fit;
mod graph;
mod icon;
mod spectro;
mod samples;
mod strain;
mod xunit;

fn main() -> eframe::Result {
    let mut screenshot = None;
    let mut open = vec![];
    // like `python pipeline.py <data_folder>`: analyse what was opened with the default settings
    let mut auto = vec![];
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--screenshot" => screenshot = args.next().map(std::path::PathBuf::from),
            "--raman" | "--pl" | "--strain" | "--strain-dialog" | "--map" | "--map-dialog" | "--advfit" | "--advfit-run" | "--mapfit" | "--mapfit-run" | "--xps" | "--xps-run" | "--afm-auto" | "--optical-auto" | "--3d" | "--faceted" | "--overlay" | "--correlate" | "--bias" | "--dark" | "--light" | "--figure" => auto.push(a),
            "--rsf" => auto.extend(args.next().map(|n| format!("rsf:{n}"))),
            // draw the spectral graphs in another X unit: ev, nm, cm-1, mev, wn (append +j for the Jacobian)
            "--xunit" => auto.extend(args.next().map(|n| format!("xunit:{n}"))),
            // 3D view angles in degrees: yaw,pitch[,exaggeration]
            "--view3d" => auto.extend(args.next().map(|n| format!("view3d:{n}"))),
            // spots for --bias, nm from the top left corner of the map: x,y,radius
            "--bias-spot" => auto.extend(args.next().map(|n| format!("bias-spot:{n}"))),
            "--show" => auto.extend(args.next().map(|n| format!("show:{n}"))),
            // write the open AFM map (2D, or 3D after --3d) as a high-resolution PNG
            "--export-afm" => auto.extend(args.next().map(|n| format!("export-afm:{n}"))),
            // used by the packaging scripts: write the app icon as a PNG and quit
            "--write-icon" => {
                let path = args.next().unwrap_or_else(|| "vantera.png".into());
                let size: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(512).clamp(16, 1024);
                let px = icon::rgba(size);
                if let Err(e) = image::save_buffer(&path, &px, size, size, image::ColorType::Rgba8) {
                    eprintln!("Could not write {path}: {e}");
                    std::process::exit(1);
                }
                return Ok(());
            }
            "--version" => {
                println!("Vantera {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            // macOS passes a process serial number when an app is started from Finder
            s if s.starts_with("-psn_") => {}
            _ => open.push(std::path::PathBuf::from(a)),
        }
    }
    let icon = eframe::egui::IconData { rgba: icon::rgba(256), width: 256, height: 256 };
    // a --screenshot run opens without taking the focus, so a check never gets in the way
    let active = screenshot.is_none();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_active(active)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 400.0])
            .with_title("Vantera - UNTITLED")
            // Linux desktops match the window to vantera.desktop by this id
            .with_app_id("vantera")
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "vantera",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot, open, auto)))),
    )
}
