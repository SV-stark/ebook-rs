use ebook_rs::{Book, ReaderServer, generate_sample_epub};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();

    let mode = args.get(1).map_or("serve", String::as_str);

    // `--auth-token <t>` (or `EBOOK_RS_AUTH_TOKEN`) protects the HTTP API.
    // `--sandbox-root <dir>` (or `EBOOK_RS_SANDBOX_ROOT`) confines the filesystem-touching MCP
    // tools; without it those tools are refused rather than left unrestricted.
    let flag_value = |name: &str| -> Option<String> {
        args.windows(2)
            .find(|w| w[0] == name)
            .map(|w| w[1].clone())
            .filter(|v| !v.is_empty())
    };

    let auth_token: Option<String> = flag_value("--auth-token")
        .or_else(|| env::var("EBOOK_RS_AUTH_TOKEN").ok())
        .filter(|t| !t.trim().is_empty());

    let sandbox_root: Option<PathBuf> = flag_value("--sandbox-root")
        .or_else(|| env::var("EBOOK_RS_SANDBOX_ROOT").ok())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    match mode {
        "--help" | "-h" | "help" => {
            print_usage();
            return Ok(());
        }
        "--version" | "-V" => {
            println!("ebook-rs {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        "mcp" => {
            eprintln!("🚀 Starting ebook-rs Model Context Protocol (MCP) server on stdio...");
            match &sandbox_root {
                Some(root) => eprintln!("🔒 MCP filesystem tools sandboxed to {}", root.display()),
                None => {
                    eprintln!("⚠️  MCP filesystem tools are DISABLED (no sandbox root configured).")
                }
            }
            ebook_rs::run_mcp_server(sandbox_root)?;
        }
        "parse" => {
            let json_only = args.iter().any(|a| a == "--json");
            let path = args
                .iter()
                .skip(2)
                .find(|a| !a.starts_with('-'))
                .ok_or("Usage: ebook-rs parse <path> [--json]")?;
            let book = Book::from_file(path)?;
            if json_only {
                let payload = serde_json::json!({
                    "metadata": book.metadata(),
                    "toc": book.toc(),
                    "spine": book.spine(),
                    "section_count": book.sections().len(),
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                println!(
                    "📖 Metadata:\n{}",
                    serde_json::to_string_pretty(book.metadata())?
                );
                println!(
                    "\n📌 Table of Contents:\n{}",
                    serde_json::to_string_pretty(book.toc())?
                );
                println!(
                    "\n📚 Spine Items ({} total):\n{}",
                    book.spine().len(),
                    serde_json::to_string_pretty(book.spine())?
                );
            }
        }
        "search" => {
            let json_only = args.iter().any(|a| a == "--json");
            let positional: Vec<&String> = args
                .iter()
                .skip(2)
                .filter(|a| !a.starts_with('-'))
                .collect();
            let path = positional
                .first()
                .ok_or("Usage: ebook-rs search <path> <query> [--json]")?;
            let query = positional
                .get(1)
                .ok_or("Usage: ebook-rs search <path> <query> [--json]")?;
            let book = Book::from_file(path)?;
            let results = book.search(query);
            if json_only {
                println!("{}", serde_json::to_string_pretty(&results)?);
            } else {
                println!("🔍 Search results for '{query}' ({} found):", results.len());
                for r in results {
                    println!(
                        "[Spine {}] CFI: {}\n    Snippet: {}\n",
                        r.spine_index, r.cfi, r.snippet
                    );
                }
            }
        }
        "locations" => {
            let json_only = args.iter().any(|a| a == "--json");
            let path = args
                .iter()
                .skip(2)
                .find(|a| !a.starts_with('-'))
                .ok_or("Usage: ebook-rs locations <path> [--json]")?;
            let book = Book::from_file(path)?;
            if json_only {
                println!("{}", serde_json::to_string_pretty(book.locations())?);
            } else {
                println!(
                    "📍 Generated Locations ({} total):",
                    book.locations().total_locations
                );
                println!(
                    "{}",
                    serde_json::to_string_pretty(&book.locations().entries)?
                );
            }
        }
        "validate" => {
            let json_only = args.iter().any(|a| a == "--json");
            let path = args
                .iter()
                .skip(2)
                .find(|a| !a.starts_with('-'))
                .ok_or("Usage: ebook-rs validate <path> [--json]")?;
            let book = Book::from_file(path)?;
            let report = book.validate();
            if json_only {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Valid: {} (errors: {}, warnings: {}, info: {})",
                    report.is_valid, report.errors_count, report.warnings_count, report.info_count
                );
                for err in &report.errors {
                    println!("[{:?}] {}: {}", err.severity, err.code, err.message);
                }
            }
            if !report.is_valid {
                return Err("Validation failed".into());
            }
        }
        "optimize" => {
            let positional: Vec<&String> = args
                .iter()
                .skip(2)
                .filter(|a| !a.starts_with('-'))
                .collect();
            let in_path = positional
                .first()
                .ok_or("Usage: ebook-rs optimize <input.epub> <output.epub>")?;
            let out_path = positional
                .get(1)
                .ok_or("Usage: ebook-rs optimize <input.epub> <output.epub>")?;
            let book = Book::from_file(in_path)?;
            let bytes =
                book.export_optimized_epub3_bytes(&ebook_rs::EpubOptimizerOptions::default())?;
            fs::write(out_path, bytes)?;
            println!("✅ Optimized EPUB 3 written to: {out_path}");
        }
        "sample" => {
            let out_path = args.get(2).map_or("sample.epub", String::as_str);
            let bytes = generate_sample_epub()?;
            fs::write(out_path, bytes)?;
            println!("✅ Generated sample EPUB file at: {out_path}");
        }
        "convert" => {
            let mut positional: Vec<&str> = Vec::new();
            let mut i = 2;
            while i < args.len() {
                let a = &args[i];
                if matches!(
                    a.as_str(),
                    "--format" | "--title" | "--author" | "--cover" | "--css" | "--passphrase"
                ) {
                    i += 2;
                    continue;
                }
                if a == "--optimize" || a == "--json" {
                    i += 1;
                    continue;
                }
                if a.starts_with('-') {
                    return Err(format!("Unknown option '{a}' for convert.").into());
                }
                positional.push(a);
                i += 1;
            }
            let in_path = *positional
                .first()
                .ok_or("Usage: ebook-rs convert <input> <output> [options]")?;
            let out_path = *positional
                .get(1)
                .ok_or("Usage: ebook-rs convert <input> <output> [options]")?;

            let book = if let Some(pp) = flag_value("--passphrase") {
                Book::from_file_with_passphrase(in_path, &pp)?
            } else {
                Book::from_file(in_path)?
            };

            let mut opts = ebook_rs::ConversionOptions::new();
            if let Some(t) = flag_value("--title") {
                opts = opts.with_title(t);
            }
            if let Some(a) = flag_value("--author") {
                opts = opts.with_author(a);
            }
            if let Some(cov_path) = flag_value("--cover") {
                let cov_bytes = fs::read(&cov_path)?;
                let ext = Path::new(&cov_path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("jpg");
                opts = opts.with_cover_image(cov_bytes, ext);
            }
            if let Some(css_path) = flag_value("--css") {
                let css_text = fs::read_to_string(&css_path)?;
                opts = opts.with_extra_css(css_text);
            }
            if args.iter().any(|a| a == "--optimize") {
                opts = opts.with_optimize_epub(true);
            }

            let out_lower = out_path.to_ascii_lowercase();
            let out_ext = Path::new(out_path)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("");
            let fmt_override = flag_value("--format");
            let target_fmt = if let Some(ref f) = fmt_override {
                f.as_str()
            } else if out_lower.ends_with(".kepub.epub") {
                "kepub"
            } else {
                out_ext
            };
            if target_fmt.eq_ignore_ascii_case("json") {
                let chunks = book.to_rag_chunks(&ebook_rs::RagChunkConfig::default());
                let json = serde_json::to_string_pretty(&chunks)?;
                fs::write(out_path, json)?;
            } else if target_fmt.eq_ignore_ascii_case("oeb") {
                book.export_oeb_dir(out_path)?;
            } else {
                let bytes = book.export_format_bytes_with_options(target_fmt, &opts)?;
                fs::write(out_path, bytes)?;
            }
            println!("✅ Converted '{in_path}' -> '{out_path}' ({target_fmt})");
        }
        "rag" => {
            let path = args
                .get(2)
                .ok_or("Usage: ebook-rs rag <path.epub> [max_tokens]")?;
            let max_tokens: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(512);

            let book = Book::from_file(path)?;
            let config = ebook_rs::RagChunkConfig {
                max_tokens,
                ..Default::default()
            };
            let chunks = book.to_rag_chunks(&config);
            println!("{}", serde_json::to_string_pretty(&chunks)?);
        }
        _ => {
            if mode.starts_with('-') && mode != "--auth-token" && mode != "--sandbox-root" {
                return Err(
                    format!("Unknown option '{mode}'. Run 'ebook-rs --help' for usage.").into(),
                );
            }
            let file_arg = if args.len() > 1 && !args[1].starts_with('-') && mode != "serve" {
                Some(&args[1])
            } else if args.len() > 2 {
                Some(&args[2])
            } else {
                None
            };

            let port: u16 = env::var("PORT")
                .unwrap_or_else(|_| "8080".to_string())
                .parse()
                .unwrap_or(8080);

            let book = if let Some(p) = file_arg {
                if Path::new(p).exists() {
                    println!("📖 Loading eBook from file: {p}");
                    Book::from_file(p)?
                } else {
                    return Err(format!("Input file not found: '{p}'").into());
                }
            } else {
                println!("💡 No EPUB file path provided. Generating built-in sample EPUB 3...");
                let bytes = generate_sample_epub()?;
                Book::from_bytes(&bytes)?
            };

            println!("✨ Title: {}", book.metadata().title);
            println!("✨ Author(s): {}", book.metadata().creators.join(", "));
            println!("✨ Spine Sections: {}", book.spine().len());
            println!(
                "✨ Locations Generated: {}",
                book.locations().total_locations
            );

            // Same sandbox the MCP mode reports, so the two modes cannot claim contradictory
            // states. `None` means "filesystem tools refused".
            let mut server = ReaderServer::new(book, port);
            if let Some(root) = sandbox_root.clone() {
                server = server.with_sandbox_root(root);
            }
            if let Some(token) = auth_token {
                server = server.try_with_auth_token(token)?;
            }
            server.listen()?;
        }
    }

    Ok(())
}

fn print_usage() {
    println!(
        "ebook-rs {} — Multi-format eBook engine & reader server

Usage:
  ebook-rs [serve] [path] [--auth-token <token>] [--sandbox-root <dir>]
  ebook-rs convert <input> <output> [--format <fmt>] [--optimize] [--title <t>] [--author <a>] [--cover <img_path>] [--css <css_path>] [--passphrase <p>]
  ebook-rs validate <path> [--json]
  ebook-rs optimize <input.epub> <output.epub>
  ebook-rs parse <path> [--json]
  ebook-rs search <path> <query> [--json]
  ebook-rs locations <path> [--json]
  ebook-rs rag <path> [max_tokens]
  ebook-rs sample [output.epub]
  ebook-rs mcp [--sandbox-root <dir>]
  ebook-rs --help | -h | --version | -V",
        env!("CARGO_PKG_VERSION")
    );
}
