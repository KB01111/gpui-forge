#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod bottom_dock;
mod canvas;
mod inspector;
mod panels;
mod renderer;
mod sandbox;
mod settings;
mod shell;
mod state;
mod theme;

use assets::ForgeAssets;
use gpui_kit::component::TitleBar;
use gpui_kit::*;

fn parse_project_arg(args: &[String]) -> Option<std::path::PathBuf> {
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--project" || arg == "-p" {
            return args.get(index + 1).map(std::path::PathBuf::from);
        }
        if !arg.starts_with('-') {
            return Some(std::path::PathBuf::from(arg));
        }
        index += 1;
    }
    None
}

fn print_help() {
    // In release builds this binary is a GUI subsystem app, so print only if a
    // console is attached; still harmless when redirected.
    println!(
        "GPUI Forge {}\n\nUsage:\n  gpui-forge [--project <path>]\n  gpui-forge --mcp [--project <path>]\n  gpui-forge --version\n\nGPUI Forge is a native Windows component designer for gpui-kit / gpui-component\nwith zero-compile live preview, deterministic Rust export and BYOK AI generation.\n\nWith --mcp it runs a newline-delimited JSON-RPC 2.0 MCP server on stdin/stdout\nfor the given project folder (tools: list_components, get_component, get_tokens,\napply_patch, export_rust, validate_project).",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .try_init();
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print_help();
        return;
    }
    if args.iter().any(|arg| arg == "--version") {
        println!("GPUI Forge {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    // Headless stdio MCP bridge: `gpui-forge --mcp --project <path>`.
    if args.iter().any(|arg| arg == "--mcp") {
        let project = parse_project_arg(&args).unwrap_or_else(|| {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        });
        if let Err(err) = forge_mcp::serve_stdio(project) {
            eprintln!("GPUI Forge MCP server error: {err}");
            std::process::exit(1);
        }
        return;
    }

    let initial_project = parse_project_arg(&args);

    // GPUI's debug element/theme frames are large on Windows; give the UI event
    // loop thread a roomy stack so debug builds launch reliably.
    let ui = std::thread::Builder::new()
        .name("forge-ui".to_string())
        .stack_size(32 * 1024 * 1024)
        .spawn(move || {
            gpui_kit::application()
                .with_assets(ForgeAssets)
                .run(move |cx| {
                    gpui_kit::init(cx);
                    let bounds = Bounds::centered(None, size(px(1500.0), px(950.0)), cx);
                    let options = WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        window_min_size: Some(size(px(1120.0), px(720.0))),
                        app_id: Some("gpui-forge".to_string()),
                        ..TitleBar::window_options()
                    };
                    let initial_project = initial_project.clone();
                    gpui_kit::open_window(options, cx, move |window, cx| {
                        cx.new(|cx| state::ForgeApp::new(initial_project.clone(), window, cx))
                    })
                    .detach_and_log_err(cx);
                });
        });
    match ui {
        Ok(handle) => {
            if let Err(err) = handle.join() {
                eprintln!("GPUI Forge UI thread exited unexpectedly: {err:?}");
            }
        }
        Err(err) => {
            eprintln!("Failed to spawn GPUI Forge UI thread: {err}");
            std::process::exit(1);
        }
    }
}
