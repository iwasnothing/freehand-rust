use std::path::PathBuf;

fn resolve_home() -> PathBuf {
    let user_home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()));
    freehand_core::paths::resolve_home(std::env::var("FREEHAND_HOME").ok().as_deref(), &user_home)
        .expect("resolve freehand home")
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let inv = match freehand_app::cli::parse_args(&refs) {
        Ok(inv) => inv,
        Err(freehand_app::AppError::Cli(code, msg)) => {
            eprintln!("{msg}");
            std::process::exit(code);
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    let home = resolve_home();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    let outcome = match inv.subcommand.as_str() {
        "web" if inv.background => {
            freehand_app::daemon::ensure(&home, freehand_core::VERSION).map(|info| {
                println!("{}", serde_json::to_string(&info).unwrap());
                0
            })
        }
        "web" => freehand_app::server::serve(&home, inv.port, inv.json)
            .await
            .map(|()| 0),
        "acp" => freehand_app::acp::serve_stdio(home).map(|()| 0),
        _ if inv.print_task.is_some() => freehand_app::runtime::run_print(&home, &cwd, &inv).await,
        _ => Ok(0),
    };

    match outcome {
        Ok(code) => std::process::exit(code),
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
