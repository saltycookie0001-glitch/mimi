//! Native Mimi: the direct-drawn pet and the Slint panel in one process, on one UI thread. Slint and winit own the
//! message loop; the pet's Win32 windows live on the same thread and get their messages from it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

slint::include_modules!();

mod args;
mod backend;
mod clock;
mod events;
mod font;
mod host;
mod import;
mod island;
mod log;
mod loupe;
mod motion;
mod notice;
mod panel;
mod panels;
mod pet;
mod picker;
mod probe;
mod rules;
mod skin;
mod strip;
mod theme;
mod themes;
mod win;

use events::{Ev, push};
use slint::{Timer, TimerMode};
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::core::w;

/// Left of the installed Mimi, whose panel is 470 px wide at the screen centre.
const DEFAULT_X: f32 = -500.0;

fn main() {
    let args = match args::parse(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    // SAFETY: a named mutex that lives as long as the process.
    let other = unsafe {
        let mutex = CreateMutexW(None, false, w!("MimiNativeDevMutex"));
        mutex.is_err() || GetLastError() == ERROR_ALREADY_EXISTS
    };
    if other {
        eprintln!("mimi-native runs already");
        std::process::exit(2);
    }
    if let Some(data) = std::env::var_os("APPDATA") {
        log::keep_in(&std::path::Path::new(&data).join(backend::FOLDER));
        log::keep_panics();
    }
    log::keep!("start {}", backend::VERSION);
    if let Err(e) = run(args) {
        eprintln!("mimi-native: {e}");
        log::line(format_args!("error: {e}"));
        // The text of an error may name a file: the run log gets the fact only.
        log::keep!("stopped by an error");
        std::process::exit(3);
    }
}

fn run(args: args::Args) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = &args.log_input {
        log::open(std::path::Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
        win::TEST_MESSAGES.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    win::OFF_SCREEN.store(args.off_screen, std::sync::atomic::Ordering::Relaxed);
    // SAFETY: before any window exists.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
    // This makes the event loop, and with it winit's own raw input registration.
    slint::BackendSelector::new()
        .with_winit_custom_application_handler(probe::Probe::default())
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_window_attributes_hook(panel::attributes)
        .select()?;
    let windows = win::Windows::new()?;
    panel::set_owner(windows.visual);
    let backend = backend::Backend::start(windows.visual.0 as usize)?;
    let lang = args.lang.unwrap_or_else(|| backend.saved_lang());
    let theme = theme::index(&args.theme.clone().unwrap_or_else(|| backend.saved_theme()));
    island::init(
        windows,
        island::Options {
            offset: args.x.unwrap_or(DEFAULT_X),
            input: !args.no_input,
            follow_loop: args.follow_loop,
            no_sleep: args.no_sleep,
            lang,
            theme,
            dump_png: args.dump_png.clone().map(std::path::PathBuf::from),
            reduced_motion: args.reduced_motion,
        },
        backend,
    )?;
    let _drivers = drivers(&args);
    slint::run_event_loop_until_quit()?;
    log::keep!("quit");
    island::shutdown();
    Ok(())
}

/// The test switches. Timers live as long as the returned value.
fn drivers(args: &args::Args) -> Vec<Timer> {
    let mut timers = Vec::new();
    let mut after = |ms: u64, mode: TimerMode, f: Box<dyn FnMut()>| {
        let timer = Timer::default();
        timer.start(mode, Duration::from_millis(ms), f);
        timers.push(timer);
    };
    if let Some(page) = args.open.clone() {
        after(
            300,
            TimerMode::SingleShot,
            Box::new(move || {
                push(Ev::PetClick(66, 20));
                if page != "home" {
                    let page = page.clone();
                    Timer::single_shot(Duration::from_millis(900), move || push(Ev::Open(page)));
                }
            }),
        );
    }
    if let Some(cycles) = args.cycle {
        let mut turns = 2 * cycles;
        after(
            800,
            TimerMode::Repeated,
            Box::new(move || {
                if turns > 0 {
                    push(if turns % 2 == 0 { Ev::PetClick(66, 20) } else { Ev::Esc(false) });
                    turns -= 1;
                }
            }),
        );
    }
    if let Some(secs) = args.quit_after {
        after((secs * 1000.0) as u64, TimerMode::SingleShot, Box::new(|| push(Ev::Quit)));
    }
    timers
}
