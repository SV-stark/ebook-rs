use ebook_rs::{
    Book, ConversionOptions, EpubOptimizerOptions, RagChunkConfig, ReaderServer,
    generate_sample_epub,
};
use lexopt::prelude::*;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut parser = lexopt::Parser::from_env();

    let Some(first) = parser.next()? else {
        return run_serve(None, env_auth_token(), env_sandbox_root());
    };

    match first {
        Short('h') | Long("help") => {
            print_usage();
            Ok(())
        }
        Short('V') | Long("version") => {
            println!("ebook-rs {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Value(val) => {
            let mode = val.to_string_lossy();
            match mode.as_ref() {
                "help" => {
                    print_usage();
                    Ok(())
                }
                "mcp" => cmd_mcp(parser),
                "parse" => cmd_parse(parser),
                "search" => cmd_search(parser),
                "locations" => cmd_locations(parser),
                "validate" => cmd_validate(parser),
                "optimize" => cmd_optimize(parser),
                "sample" => cmd_sample(parser),
                "convert" => cmd_convert(parser),
                "rag" => cmd_rag(parser),
                "serve" => cmd_serve(parser, None),
                other => cmd_serve(parser, Some(other.to_string())),
            }
        }
        Long("auth-token") => {
            let token = non_empty(parser.value()?.string()?);
            cmd_serve_with_initial(parser, token.or_else(env_auth_token), env_sandbox_root())
        }
        Long("sandbox-root") => {
            let root = non_empty(parser.value()?.string()?).map(PathBuf::from);
            cmd_serve_with_initial(parser, env_auth_token(), root.or_else(env_sandbox_root))
        }
        other => Err(other.unexpected().into()),
    }
}

fn non_empty(s: String) -> Option<String> {
    if s.trim().is_empty() { None } else { Some(s) }
}

fn env_auth_token() -> Option<String> {
    env::var("EBOOK_RS_AUTH_TOKEN").ok().and_then(non_empty)
}

fn env_sandbox_root() -> Option<PathBuf> {
    env::var("EBOOK_RS_SANDBOX_ROOT")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
}

fn cmd_mcp(mut parser: lexopt::Parser) -> Result<(), Box<dyn std::error::Error>> {
    let mut sandbox_root = env_sandbox_root();
    while let Some(arg) = parser.next()? {
        match arg {
            Long("sandbox-root") => {
                sandbox_root = non_empty(parser.value()?.string()?).map(PathBuf::from);
            }
            Short('h') | Long("help") => {
                println!("Usage: ebook-rs mcp [--sandbox-root <dir>]");
                return Ok(());
            }
            _ => return Err(arg.unexpected().into()),
        }
    }
    eprintln!("🚀 Starting ebook-rs Model Context Protocol (MCP) server on stdio...");
    match &sandbox_root {
        Some(root) => eprintln!("🔒 MCP filesystem tools sandboxed to {}", root.display()),
        None => eprintln!("⚠️  MCP filesystem tools are DISABLED (no sandbox root configured)."),
    }
    ebook_rs::run_mcp_server(sandbox_root)?;
    Ok(())
}

fn cmd_parse(mut parser: lexopt::Parser) -> Result<(), Box<dyn std::error::Error>> {
    let mut json_only = false;
    let mut path: Option<String> = None;
    while let Some(arg) = parser.next()? {
        match arg {
            Long("json") => json_only = true,
            Short('h') | Long("help") => {
                println!("Usage: ebook-rs parse <path> [--json]");
                return Ok(());
            }
            Value(v) if path.is_none() => path = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    let path = path.ok_or("Usage: ebook-rs parse <path> [--json]")?;
    let book = Book::from_file(&path)?;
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
    Ok(())
}

fn cmd_search(mut parser: lexopt::Parser) -> Result<(), Box<dyn std::error::Error>> {
    let mut json_only = false;
    let mut path: Option<String> = None;
    let mut query: Option<String> = None;
    while let Some(arg) = parser.next()? {
        match arg {
            Long("json") => json_only = true,
            Short('h') | Long("help") => {
                println!("Usage: ebook-rs search <path> <query> [--json]");
                return Ok(());
            }
            Value(v) if path.is_none() => path = Some(v.string()?),
            Value(v) if query.is_none() => query = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    let path = path.ok_or("Usage: ebook-rs search <path> <query> [--json]")?;
    let query = query.ok_or("Usage: ebook-rs search <path> <query> [--json]")?;
    let book = Book::from_file(&path)?;
    let results = book.search(&query);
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
    Ok(())
}

fn cmd_locations(mut parser: lexopt::Parser) -> Result<(), Box<dyn std::error::Error>> {
    let mut json_only = false;
    let mut path: Option<String> = None;
    while let Some(arg) = parser.next()? {
        match arg {
            Long("json") => json_only = true,
            Short('h') | Long("help") => {
                println!("Usage: ebook-rs locations <path> [--json]");
                return Ok(());
            }
            Value(v) if path.is_none() => path = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    let path = path.ok_or("Usage: ebook-rs locations <path> [--json]")?;
    let book = Book::from_file(&path)?;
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
    Ok(())
}

fn cmd_validate(mut parser: lexopt::Parser) -> Result<(), Box<dyn std::error::Error>> {
    let mut json_only = false;
    let mut path: Option<String> = None;
    while let Some(arg) = parser.next()? {
        match arg {
            Long("json") => json_only = true,
            Short('h') | Long("help") => {
                println!("Usage: ebook-rs validate <path> [--json]");
                return Ok(());
            }
            Value(v) if path.is_none() => path = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    let path = path.ok_or("Usage: ebook-rs validate <path> [--json]")?;
    let book = Book::from_file(&path)?;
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
    Ok(())
}

fn cmd_optimize(mut parser: lexopt::Parser) -> Result<(), Box<dyn std::error::Error>> {
    let mut in_path: Option<String> = None;
    let mut out_path: Option<String> = None;
    while let Some(arg) = parser.next()? {
        match arg {
            Short('h') | Long("help") => {
                println!("Usage: ebook-rs optimize <input.epub> <output.epub>");
                return Ok(());
            }
            Value(v) if in_path.is_none() => in_path = Some(v.string()?),
            Value(v) if out_path.is_none() => out_path = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    let in_path = in_path.ok_or("Usage: ebook-rs optimize <input.epub> <output.epub>")?;
    let out_path = out_path.ok_or("Usage: ebook-rs optimize <input.epub> <output.epub>")?;
    let book = Book::from_file(&in_path)?;
    let bytes = book.export_optimized_epub3_bytes(&EpubOptimizerOptions::default())?;
    fs::write(&out_path, bytes)?;
    println!("✅ Optimized EPUB 3 written to: {out_path}");
    Ok(())
}

fn cmd_sample(mut parser: lexopt::Parser) -> Result<(), Box<dyn std::error::Error>> {
    let mut out_path: Option<String> = None;
    while let Some(arg) = parser.next()? {
        match arg {
            Short('h') | Long("help") => {
                println!("Usage: ebook-rs sample [output.epub]");
                return Ok(());
            }
            Value(v) if out_path.is_none() => out_path = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    let out_path = out_path.as_deref().unwrap_or("sample.epub");
    let bytes = generate_sample_epub()?;
    fs::write(out_path, bytes)?;
    println!("✅ Generated sample EPUB file at: {out_path}");
    Ok(())
}

fn cmd_convert(mut parser: lexopt::Parser) -> Result<(), Box<dyn std::error::Error>> {
    let mut in_path: Option<String> = None;
    let mut out_path: Option<String> = None;
    let mut fmt_override: Option<String> = None;
    let mut passphrase: Option<String> = None;
    let mut opts = ConversionOptions::new();

    while let Some(arg) = parser.next()? {
        match arg {
            Long("format") => fmt_override = Some(parser.value()?.string()?),
            Long("title") => opts = opts.with_title(parser.value()?.string()?),
            Long("author") => opts = opts.with_author(parser.value()?.string()?),
            Long("passphrase") => passphrase = Some(parser.value()?.string()?),
            Long("cover") => {
                let cov_path = parser.value()?.string()?;
                let cov_bytes = fs::read(&cov_path)?;
                let ext = Path::new(&cov_path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("jpg");
                opts = opts.with_cover_image(cov_bytes, ext);
            }
            Long("css") => {
                let css_path = parser.value()?.string()?;
                let css_text = fs::read_to_string(&css_path)?;
                opts = opts.with_extra_css(css_text);
            }
            Long("optimize") => opts = opts.with_optimize_epub(true),
            Short('h') | Long("help") => {
                println!(
                    "Usage: ebook-rs convert <input> <output> [--format <fmt>] [--optimize] [--title <t>] [--author <a>] [--cover <img_path>] [--css <css_path>] [--passphrase <p>]"
                );
                return Ok(());
            }
            Value(v) if in_path.is_none() => in_path = Some(v.string()?),
            Value(v) if out_path.is_none() => out_path = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }

    let in_path = in_path.ok_or("Usage: ebook-rs convert <input> <output> [options]")?;
    let out_path = out_path.ok_or("Usage: ebook-rs convert <input> <output> [options]")?;

    let mut loader = Book::options();
    if let Some(ref pp) = passphrase {
        loader = loader.passphrase(pp);
    }
    let book = loader.open_file(&in_path)?;

    let out_lower = out_path.to_ascii_lowercase();
    let out_ext = Path::new(&out_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let target_fmt = if let Some(ref f) = fmt_override {
        f.as_str()
    } else if out_lower.ends_with(".kepub.epub") {
        "kepub"
    } else {
        out_ext
    };

    if target_fmt.eq_ignore_ascii_case("json") {
        let chunks = book.to_rag_chunks(&RagChunkConfig::default());
        let json = serde_json::to_string_pretty(&chunks)?;
        fs::write(&out_path, json)?;
    } else if target_fmt.eq_ignore_ascii_case("oeb") {
        book.export_oeb_dir(&out_path)?;
    } else {
        let bytes = book.export_format_bytes_with_options(target_fmt, &opts)?;
        fs::write(&out_path, bytes)?;
    }
    println!("✅ Converted '{in_path}' -> '{out_path}' ({target_fmt})");
    Ok(())
}

fn cmd_rag(mut parser: lexopt::Parser) -> Result<(), Box<dyn std::error::Error>> {
    let mut path: Option<String> = None;
    let mut max_tokens: usize = 512;
    let mut seen_tokens = false;
    while let Some(arg) = parser.next()? {
        match arg {
            Short('h') | Long("help") => {
                println!("Usage: ebook-rs rag <path.epub> [max_tokens]");
                return Ok(());
            }
            Value(v) if path.is_none() => path = Some(v.string()?),
            Value(v) if !seen_tokens => {
                max_tokens = v.string()?.parse()?;
                seen_tokens = true;
            }
            _ => return Err(arg.unexpected().into()),
        }
    }
    let path = path.ok_or("Usage: ebook-rs rag <path.epub> [max_tokens]")?;
    let book = Book::from_file(&path)?;
    let config = RagChunkConfig {
        max_tokens,
        ..Default::default()
    };
    let chunks = book.to_rag_chunks(&config);
    println!("{}", serde_json::to_string_pretty(&chunks)?);
    Ok(())
}

fn cmd_serve(
    parser: lexopt::Parser,
    initial_file: Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    cmd_serve_with_args(parser, initial_file, env_auth_token(), env_sandbox_root())
}

fn cmd_serve_with_initial(
    parser: lexopt::Parser,
    auth_token: Option<String>,
    sandbox_root: Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    cmd_serve_with_args(parser, None, auth_token, sandbox_root)
}

fn cmd_serve_with_args(
    mut parser: lexopt::Parser,
    mut file_arg: Option<String>,
    mut auth_token: Option<String>,
    mut sandbox_root: Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    while let Some(arg) = parser.next()? {
        match arg {
            Long("auth-token") => {
                auth_token = non_empty(parser.value()?.string()?);
            }
            Long("sandbox-root") => {
                sandbox_root = non_empty(parser.value()?.string()?).map(PathBuf::from);
            }
            Short('h') | Long("help") => {
                print_usage();
                return Ok(());
            }
            Value(v) if file_arg.is_none() => file_arg = Some(v.string()?),
            _ => return Err(arg.unexpected().into()),
        }
    }
    run_serve(file_arg.as_deref(), auth_token, sandbox_root)
}

fn run_serve(
    file_arg: Option<&str>,
    auth_token: Option<String>,
    sandbox_root: Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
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
    if let Some(root) = sandbox_root {
        server = server.with_sandbox_root(root);
    }
    if let Some(token) = auth_token {
        server = server.try_with_auth_token(token)?;
    }
    server.listen()?;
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
