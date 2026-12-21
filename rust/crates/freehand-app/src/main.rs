fn main() {
    let args: Vec<String> = std::env::args().collect();
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    match freehand_app::cli::parse_args(&refs) {
        Ok(inv) => {
            if inv.subcommand == "web" && args.iter().any(|a| a == "--background") {
                let home = freehand_core::paths::resolve_home(
                    std::env::var("FREEHAND_HOME").ok().as_deref(),
                    std::path::Path::new(&std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())),
                )
                .expect("home");
                let info =
                    freehand_app::daemon::ensure(&home, freehand_core::VERSION).expect("daemon");
                println!("{}", serde_json::to_string(&info).unwrap());
            }
        }
        Err(freehand_app::AppError::Cli(code, msg)) => {
            eprintln!("{msg}");
            std::process::exit(code);
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
