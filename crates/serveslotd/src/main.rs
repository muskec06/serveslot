//! Serveslot plugin host daemon.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const USAGE: &str = "usage: serveslotd [--version | --help]\n       serveslotd check <folder>\n       serveslotd run <folder> [--state-dir <dir>] [--runtime-root <dir>]   (folder: /var/lib/serveslot/slots for installed packages)";

fn run(args: &[String]) -> ExitCode {
    let mut dir = None;
    let mut state_dir = std::env::var_os("SERVESLOT_STATE_DIR").map(PathBuf::from);
    let mut runtime_root: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--runtime-root" => match it.next() {
                Some(v) => runtime_root = Some(v.into()),
                None => return usage(),
            },
            "--state-dir" => match it.next() {
                Some(v) => state_dir = Some(v.into()),
                None => return usage(),
            },
            _ if dir.is_none() && !a.starts_with('-') => dir = Some(PathBuf::from(a)),
            _ => return usage(),
        }
    }
    let Some(dir) = dir else { return usage() };
    let stop = Arc::new(AtomicBool::new(false));
    for sig in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        if let Err(e) = signal_hook::flag::register(sig, Arc::clone(&stop)) {
            eprintln!("serveslotd: cannot handle signal {sig}: {e}");
            return ExitCode::FAILURE;
        }
    }
    let cfg = serveslotd::server_config(state_dir);
    let log = |m: &str| eprintln!("serveslotd: {m}");
    match serveslotd::run_with_runtime(&dir, cfg, &stop, runtime_root.as_deref(), log) {
        Ok(()) => ExitCode::SUCCESS,
        Err(errs) => {
            for e in errs {
                eprintln!("error: {e}");
            }
            ExitCode::FAILURE
        }
    }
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
        Some("keygen" | "pack" | "inspect" | "unpack" | "install") => {
            match serveslotd::package::command(&args) {
                None => usage(),
                Some(Ok(text)) => {
                    println!("{}", text.trim_end());
                    ExitCode::SUCCESS
                }
                Some(Err(e)) => {
                    eprintln!("serveslotd {}: {e}", args[0]);
                    ExitCode::FAILURE
                }
            }
        }
        _ => usage(),
    }
}
