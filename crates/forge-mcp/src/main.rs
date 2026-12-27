use forge_mcp::McpServer;
use std::path::PathBuf;

fn print_usage() {
    eprintln!(
        "forge-mcp {}\n\nUsage:\n  forge-mcp [--project <path>]\n  forge-mcp <project-path>\n\nRuns a newline-delimited JSON-RPC 2.0 MCP server over stdin/stdout for a GPUI Forge project folder.\nIf no path is given the current directory is used.",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() {
    let mut project: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--project" | "-p" => {
                project = args.next().map(PathBuf::from);
            }
            "--help" | "-h" => {
                print_usage();
                return;
            }
            "--version" => {
                println!("forge-mcp {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            other if !other.starts_with('-') => {
                if project.is_none() {
                    project = Some(PathBuf::from(other));
                }
            }
            other => {
                eprintln!("Unknown argument: {other}");
                print_usage();
                std::process::exit(2);
            }
        }
    }
    let root = project.unwrap_or_else(|| {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    });
    let server = McpServer::new(root);
    if let Err(err) = server.serve_stdio() {
        eprintln!("GPUI Forge MCP server error: {err}");
        std::process::exit(1);
    }
}
