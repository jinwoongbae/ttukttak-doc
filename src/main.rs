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

use entities::document::{api as io, layout, render};
use shared::lib::fonts;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // ttukttak-doc --shot <file> <out.png> [page]   draws one page to a PNG
    // ttukttak-doc --text <file>                    prints the text
    if args.first().map(String::as_str) == Some("--shot") && args.len() >= 3 {
        attach_console();
        let page: usize = args.get(3).and_then(|p| p.parse().ok()).unwrap_or(1);
        match shot(&PathBuf::from(&args[1]), &PathBuf::from(&args[2]), page) {
            Ok(msg) => println!("{msg}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    if args.first().map(String::as_str) == Some("--text") && args.len() >= 2 {
        attach_console();
        match io::open(&PathBuf::from(&args[1])) {
            Ok(d) => print!("{}", d.plain_text()),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // ttukttak-doc --convert <in> <out>   saves in the format of <out>'s extension
    if args.first().map(String::as_str) == Some("--convert") && args.len() >= 3 {
        attach_console();
        let out = PathBuf::from(&args[2]);
        // A docx carries the fonts its reader may not have.
        let db = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx")).then(fonts::FontDb::system);
        let r = io::open(&PathBuf::from(&args[1])).and_then(|d| io::save_with_fonts(&d, &out, db.as_ref()));
        if let Err(e) = r {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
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

fn shot(path: &std::path::Path, out: &std::path::Path, page: usize) -> Result<String, String> {
    let t = std::time::Instant::now();
    let doc = io::open(path)?;
    let t_read = t.elapsed();
    let mut fonts = fonts::FontDb::system();
    let t_fonts = t.elapsed();
    let lay = layout::Layouter::run(&doc, &mut fonts);
    let t_lay = t.elapsed();
    let p = lay.pages.get(page.saturating_sub(1)).ok_or_else(|| format!("{}쪽이 없습니다 (전체 {}쪽)", page, lay.pages.len()))?;
    let mut r = render::Renderer::default();
    let pm = r.page(&doc, &fonts, p, 150.0 / 72.0);
    pm.save_png(out).map_err(|e| e.to_string())?;
    let skipped: Vec<String> = doc.skipped.iter().map(|(n, c)| format!("{n} {c}")).collect();
    Ok(format!(
        "pages: {}, paragraphs: {}, read {:?}, fonts {:?}, layout {:?}, total {:?}, skipped: [{}]",
        lay.pages.len(),
        doc.para_paths().len(),
        t_read,
        t_fonts - t_read,
        t_lay - t_fonts,
        t.elapsed(),
        skipped.join(", ")
    ))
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
