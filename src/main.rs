//! Floor Plan Builder: a simple floor plan editor with walls, rooms, doors, windows and an
//! editable gallery of drop-in objects with size parameters.

// Windows release builds are windowed programs, so opening the app shows no console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod builder;
mod chat;
mod draw;
mod elevation;
mod files;
mod headroom;
mod model;
mod pdf;
mod recovery;
mod report;
mod sheet;
mod units;
mod walls;

/// The version people see; it comes from Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

use std::path::PathBuf;

/// A windowed program has no console of its own. When started from a terminal, borrow that one
/// so the command-line options can still print. Redirected output is left as it is.
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: takes a plain integer and only returns failure when there is no parent console.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn main() -> eframe::Result<()> {
    #[cfg(windows)]
    attach_parent_console();

    let mut shot: Option<PathBuf> = None;
    let mut file: Option<PathBuf> = None;
    let mut ask: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut report_out: Option<PathBuf> = None;
    let mut units: Option<units::Units> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--version" || a == "-V" {
            println!("Floor Plan Builder {VERSION}");
            return Ok(());
        } else if a == "--screenshot" {
            shot = args.next().map(PathBuf::from);
        } else if a == "--ask" {
            ask = args.next();
        } else if a == "--report" {
            report_out = args.next().map(PathBuf::from);
        } else if a == "--units" {
            units = args.next().and_then(|u| match u.to_lowercase().as_str() {
                "mm" => Some(units::Units::Mm),
                "cm" => Some(units::Units::Cm),
                "m" => Some(units::Units::M),
                "in" => Some(units::Units::In),
                "ft" | "ftin" | "ft-in" => Some(units::Units::FtIn),
                _ => None,
            });
        } else if a == "--out" {
            out = args.next().map(PathBuf::from);
        } else if !a.starts_with("--") {
            file = Some(PathBuf::from(a));
        }
    }

    if let Some(pdf_path) = report_out {
        // `--report out.pdf [plan.fplan] [--units ft-in]`: write the PDF report without the window.
        let mut plan = match &file {
            Some(p) => match files::read_limited(p).and_then(|t| model::Plan::from_json(&t)) {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            },
            None => model::Plan::sample(),
        };
        if let Some(u) = units {
            plan.units = u;
        }
        let mut opts = report::ReportOptions::default();
        opts.show.units = plan.units;
        if plan.units.is_imperial() {
            opts.paper = report::Paper::Letter;
        }
        let name = file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Sample plan".into());
        let date = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        let bytes = report::build(&plan, &opts, &name, &date);
        if let Err(e) = files::write_safely(&pdf_path, bytes) {
            eprintln!("Could not save {}: {e}", pdf_path.display());
            std::process::exit(1);
        }
        println!("Saved {}", pdf_path.display());
        return Ok(());
    }

    if let Some(request) = ask {
        std::process::exit(match ask_headless(&request, file.as_deref(), out.as_deref()) {
            Ok(msg) => {
                println!("{msg}");
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        });
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Floor Plan Builder")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([900.0, 560.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    if shot.is_some() {
        // A check run must never take focus away from the person.
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if shot.is_some() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native("Floor Plan Builder", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, shot, file)))))
}

/// `--ask "description" [plan.fplan] --out result.fplan`: build a plan with the assistant
/// without opening the window (for scripts and other agents).
fn ask_headless(request: &str, input: Option<&std::path::Path>, out: Option<&std::path::Path>) -> Result<String, String> {
    let out = out.ok_or("Give --out <file.fplan> to say where to save the plan.")?;
    let mut plan = match input {
        Some(p) => {
            let text = files::read_limited(p).map_err(|e| format!("{}: {e}", p.display()))?;
            model::Plan::from_json(&text)?
        }
        None => model::Plan::default(),
    };
    let backend = chat::resolve(chat::Backend::Auto)?;
    let prompt = chat::build_prompt(request, &plan, &model::Gallery::defaults(), &[]);
    let rx = chat::start(backend, prompt);
    let (reply, via) = rx.recv_timeout(chat::TIMEOUT + std::time::Duration::from_secs(10)).map_err(|_| "No answer from the assistant.")??;
    if reply.mode.eq_ignore_ascii_case("replace") {
        plan.objects.clear();
    }
    let n = reply.objects.len();
    let left_out = if reply.unreadable > 0 { format!("; {} more could not be read and were left out", reply.unreadable) } else { String::new() };
    plan.objects.extend(reply.objects);
    files::write_safely(out, plan.to_json()?).map_err(|e| format!("Could not save {}: {e}", out.display()))?;
    Ok(format!("{} ({n} objects from {via}{left_out}, saved to {})", reply.message, out.display()))
}
