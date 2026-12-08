//! Serveslot plugin host daemon.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const USAGE: &str = "usage: serveslotd [--version | --help]\n       serveslotd check <folder>\n       serveslotd run [<folder>] [--state-dir <dir>] [--runtime-root <dir>] [--metrics-file <file>]   (default folder: /var/lib/serveslot/slots as root, ~/.local/share/serveslot/slots otherwise)\n       serveslotd status [--json] [--state-dir <dir>]   (asks the running serveslotd)\n       serveslotd service run <folder> [...]   (Windows: as a service started by the SCM)";

/// The arguments of `serveslotd run`.
struct RunArgs {
    dir: PathBuf,
    state_dir: Option<PathBuf>,
    runtime_root: Option<PathBuf>,
    metrics_file: Option<PathBuf>,
}

fn parse_run(args: &[String]) -> Option<RunArgs> {
    let mut dir = None;
    let mut state_dir = std::env::var_os("SERVESLOT_STATE_DIR").map(PathBuf::from);
    let mut runtime_root: Option<PathBuf> = None;
    let mut metrics_file: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--runtime-root" => runtime_root = Some(it.next()?.into()),
            "--state-dir" => state_dir = Some(it.next()?.into()),
            "--metrics-file" => metrics_file = Some(it.next()?.into()),
            _ if dir.is_none() && !a.starts_with('-') => dir = Some(PathBuf::from(a)),
            _ => return None,
        }
    }
    let dir = match dir {
        Some(d) => d,
        None => {
            // The default folder: created if missing, so a fresh user
            // session starts with no plugins instead of an error.
            let d = serveslotd::paths::defaults().slots;
            if let Err(e) = std::fs::create_dir_all(&d) {
                eprintln!("serveslotd: {}: {e}", d.display());
            }
            d
        }
    };
    Some(RunArgs {
        dir,
        state_dir,
        runtime_root,
        metrics_file,
    })
}

fn run(args: &[String]) -> ExitCode {
    let Some(RunArgs {
        dir,
        state_dir,
        runtime_root,
        metrics_file,
    }) = parse_run(args)
    else {
        return usage();
    };
    let stop = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        if let Err(e) = signal_hook::flag::register(sig, Arc::clone(&stop)) {
            eprintln!("serveslotd: cannot handle signal {sig}: {e}");
            return ExitCode::FAILURE;
        }
    }
    #[allow(unused_mut)]
    let mut cfg = serveslotd::server_config(state_dir);
    let mut log: Box<dyn FnMut(&str)> = Box::new(|m: &str| eprintln!("serveslotd: {m}"));
    // Windows: a version started by the launcher (handoff.rs) stops on its
    // event and, under the service, logs like the service.
    #[cfg(windows)]
    {
        serveslotd::handoff::watch_stop_event(Arc::clone(&stop));
        if let Some(f) = std::env::var_os(serveslotd::handoff::LOG_FILE_ENV) {
            log = Box::new(serveslotd::winservice::file_logger(f.as_ref()));
            cfg.line_sink = Some(serveslotd::winservice::eventlog_sink());
        }
    }
    let observe = serveslotd::Observe {
        metrics_file,
        ..Default::default()
    };
    match serveslotd::run_observed(
        &dir,
        cfg,
        &stop,
        runtime_root.as_deref(),
        &observe,
        &mut log,
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(errs) => {
            for e in errs {
                eprintln!("error: {e}");
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(unix)]
fn status(args: &[String]) -> ExitCode {
    let mut json = false;
    let mut state_dir = std::env::var_os("SERVESLOT_STATE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| serveslotd::paths::defaults().state);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--state-dir" => match it.next() {
                Some(d) => state_dir = d.into(),
                None => return usage(),
            },
            _ => return usage(),
        }
    }
    match serveslotd::status::query(&state_dir, json) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("serveslotd status: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(unix))]
fn status(_args: &[String]) -> ExitCode {
    eprintln!("serveslotd status: not available on this platform yet");
    ExitCode::FAILURE
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}\n{}", serveslotd::package::USAGE);
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") => {
            println!("serveslotd {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--help") => {
            println!("{USAGE}\n{}", serveslotd::package::USAGE);
            ExitCode::SUCCESS
        }
        Some("check") if args.len() == 2 => {
            let errs = serveslotd::check(args[1].as_ref());
            for e in &errs {
                eprintln!("error: {e}");
            }
            if errs.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Some("run") => run(&args[1..]),
        Some("status") => status(&args[1..]),
        Some("service") if args.get(1).map(String::as_str) == Some("run") => service(&args[2..]),
        Some(
            "keygen" | "pack" | "inspect" | "unpack" | "install" | "uninstall" | "sign-sums"
            | "verify-sums",
        ) => match serveslotd::package::command(&args) {
            None => usage(),
            Some(Ok(text)) => {
                println!("{}", text.trim_end());
                ExitCode::SUCCESS
            }
            Some(Err(e)) => {
                eprintln!("serveslotd {}: {e}", args[0]);
                ExitCode::FAILURE
            }
        },
        _ => usage(),
    }
}

#[cfg(windows)]
fn service(args: &[String]) -> ExitCode {
    let Some(RunArgs {
        dir,
        state_dir,
        runtime_root,
        ..
    }) = parse_run(args)
    else {
        return usage();
    };
    let job = serveslotd::winservice::Job {
        dir,
        state_dir,
        runtime_root,
    };
    match serveslotd::winservice::dispatch(job) {
        Ok(0) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("serveslotd service: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(unix)]
fn service(_args: &[String]) -> ExitCode {
    eprintln!("serveslotd service: Windows only; use systemd or launchd (docs/SERVER.md)");
    ExitCode::FAILURE
}
