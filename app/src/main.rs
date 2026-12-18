#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#![forbid(unsafe_code)]
#![allow(non_snake_case)]
use eframe::egui;
use std::{
    ffi::OsStr,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tracknest::brand;
use tracknest::{check, studio};
#[cfg(windows)]
fn configure_taskbar() {
    // The Shell otherwise infers identity from the executable path. Keep
    // portable copies and updates in one group without claiming a file type.
    if let Err(error) = winsafe::SetCurrentProcessExplicitAppUserModelID("Tracknest.Studio.Desktop")
    {
        eprintln!("Windows could not group Tracknest windows ({error}).");
    }
}

#[cfg(windows)]
#[test]
fn windows_reports_the_same_project_identity_in_every_build_folder() {
    configure_taskbar();
    assert_eq!(
        winsafe::GetCurrentProcessExplicitAppUserModelID().as_deref(),
        Ok("Tracknest.Studio.Desktop")
    );
}

fn main() -> eframe::Result {
    #[cfg(windows)]
    configure_taskbar();
    let mut args = std::env::args_os().skip(1);
    let first = args.next();
    let paced = first.as_deref() == Some(OsStr::new("--verify-playback"));
    if paced || first.as_deref() == Some(OsStr::new("--verify-import")) {
        let (Some(source), Some(report)) = (
            args.next().map(PathBuf::from),
            args.next().map(PathBuf::from),
        ) else {
            std::process::exit(2);
        };
        let diagnose = if paced {
            check::verify_playback
        } else {
            check::verify_import
        };
        if args.next().is_some() || diagnose(&source, &report).is_err() {
            std::process::exit(1);
        }
        return Ok(());
    }
    if first.as_deref() == Some(OsStr::new("--verify")) {
        let Some(dir) = args.next().map(PathBuf::from) else {
            std::process::exit(2)
        };
        if check::verify(&dir).is_err() {
            std::process::exit(1)
        }
        return Ok(());
    }
    let verify = args.next().as_deref() == Some(OsStr::new("--verify-open"));
    let path = first.map(PathBuf::from);
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(brand::window_icon())
            .with_inner_size([1370., 835.])
            .with_min_inner_size([980., 640.]),
        ..Default::default()
    };
    if verify {
        options.viewport = options.viewport.with_visible(false).with_active(false);
    }
    let completion = Arc::new(AtomicBool::new(false));
    let flag = completion.clone();
    let result = eframe::run_native(
        "Tracknest",
        options,
        Box::new(move |cc| {
            studio::theme(&cc.egui_ctx);
            let mut app = if verify {
                studio::Studio::silent()
            } else {
                studio::Studio::new()
            };
            if let Some(path) = path.as_ref() {
                app.launch_file(path.clone());
            }
            if verify {
                // Eframe shows the window after its first native paint. Exercise the real
                // OpenGL initialization, loader and egui tree, then end before that paint.
                let target = path.as_deref().ok_or("A local project path is required")?;
                check::native_open(&cc.egui_ctx, &mut app, target)?;
                flag.store(true, Ordering::Release);
                return Err("Intentional end of the native open check before presentation".into());
            }
            Ok(Box::new(app))
        }),
    );
    if verify && completion.load(Ordering::Acquire) {
        return Ok(());
    }
    result
}
