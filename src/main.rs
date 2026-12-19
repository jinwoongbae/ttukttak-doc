#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod entities;
mod features;
#[cfg(test)]
mod fuzz_tests;
#[cfg(test)]
mod layers;
mod shared;
mod widgets;

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // An MCP server for AI tools, on stdin/stdout.
    if args.first().is_some_and(|a| a == "--mcp") {
        if let Err(e) = app::mcp::serve() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    // Command-line use (`--help` lists it): no window.
    if args.first().is_some_and(|a| app::cli::COMMANDS.contains(&a.as_str())) {
        attach_console();
        if let Some(r) = app::cli::run(&args) {
            if let Err(e) = r {
                eprintln!("오류: {e}");
                std::process::exit(1);
            }
            return;
        }
    }
    // The document is the first argument that is neither an option nor an option's value.
    let open = args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && (*i == 0 || !matches!(args[i - 1].as_str(), "--capture" | "--type"))).map(|(_, a)| PathBuf::from(a));
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let capture = opt("--capture").map(PathBuf::from);
    let script = opt("--type");
    let mut vb = eframe::egui::ViewportBuilder::default().with_title("뚝딱문서").with_inner_size([1200.0, 860.0]);
    vb = if capture.is_some() { vb.with_active(false).with_position([40.0, 40.0]) } else { vb.with_maximized(true) };
    let options = eframe::NativeOptions {
        viewport: vb
            .with_min_inner_size([700.0, 480.0])
            .with_drag_and_drop(true)
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap_or_default()),
        ..Default::default()
    };
    let r = eframe::run_native(
        "뚝딱문서",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc, open);
            app.capture = capture;
            app.script = script;
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = r {
        eprintln!("{e}");
    }
}

#[cfg(windows)]
fn attach_console() {
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
    }
    unsafe {
        AttachConsole(u32::MAX);
    }
}

#[cfg(not(windows))]
fn attach_console() {}
