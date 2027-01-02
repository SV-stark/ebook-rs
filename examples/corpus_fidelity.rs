use ebook_rs::Book;
use std::collections::BTreeMap;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn keyword_for(base: &str) -> &'static str {
    let low = base.to_ascii_lowercase();
    if low.contains("dracula") {
        "Dracula"
    } else if low.contains("mobi dick") || low.contains("moby") {
        "Ahab"
    } else if low.contains("tale of two cities") {
        "Carton"
    } else {
        "the"
    }
}

fn dir_size(path: &Path) -> u64 {
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for e in entries.flatten() {
            total += dir_size(&e.path());
        }
    }
    total
}

fn count_words(book: &Book) -> usize {
    book.sections()
        .iter()
        .map(|s| s.plain_text.split_whitespace().count())
        .sum()
}

fn count_images(book: &Book) -> usize {
    book.manifest()
        .values()
        .filter(|m| m.media_type.starts_with("image/"))
        .count()
}

struct Row {
    fmt: String,
    status: String,
    size_kb: f64,
    ms: f64,
    mb_s: f64,
    sections: usize,
    words: usize,
    toc: usize,
    images: usize,
    hits: usize,
    title_ok: bool,
    rt_ok: bool,
    note: String,
}

fn main() {
    let target_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("corpus"));

    let mut groups: BTreeMap<String, Vec<(String, PathBuf)>> = BTreeMap::new();
    let entries = fs::read_dir(&target_dir).unwrap_or_else(|e| {
        eprintln!("Failed to read {}: {e}", target_dir.display());
        std::process::exit(1);
    });

    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if path.is_dir() {
            if let Some(base) = name.strip_suffix("_oeb") {
                groups
                    .entry(base.to_string())
                    .or_default()
                    .push(("oeb".to_string(), path));
            }
        } else if path.is_file()
            && let (Some(base), Some(ext)) = (
                path.file_stem().and_then(|s| s.to_str()),
                path.extension().and_then(|s| s.to_str()),
            )
        {
            groups
                .entry(base.to_string())
                .or_default()
                .push((ext.to_ascii_lowercase(), path));
        }
    }

    println!("# Corpus Parsing Fidelity & Speed Report\n");
    println!("Directory: `{}`\n", target_dir.display());

    let mut total_ok = 0usize;
    let mut total_err = 0usize;
    let mut total_panic = 0usize;
    let mut total_rt_ok = 0usize;

    for (base, mut items) in groups {
        // Put epub first as baseline
        items.sort_by(|a, b| match (a.0 == "epub", b.0 == "epub") {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.0.cmp(&b.0),
        });

        let kw = keyword_for(&base);
        let mut baseline_words: Option<usize> = None;
        let mut baseline_title: String = String::new();
        let mut rows: Vec<Row> = Vec::new();

        for (fmt, path) in items {
            let size_bytes = dir_size(&path);
            let size_kb = size_bytes as f64 / 1024.0;
            let t0 = Instant::now();
            let res = catch_unwind(AssertUnwindSafe(|| Book::from_file(&path)));
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let mb_s = if ms > 0.0 {
                (size_bytes as f64 / (1024.0 * 1024.0)) / (ms / 1000.0)
            } else {
                0.0
            };

            match res {
                Ok(Ok(book)) => {
                    total_ok += 1;
                    let words = count_words(&book);
                    let sections = book.sections().len();
                    let toc = book.toc().len();
                    let images = count_images(&book);
                    let hits = book.search(kw).len();
                    let title = book.metadata().title.trim().to_string();

                    if fmt == "epub" {
                        baseline_words = Some(words);
                        baseline_title = title.to_ascii_lowercase();
                    }

                    let title_ok = if baseline_title.is_empty() {
                        !title.is_empty()
                    } else {
                        let tl = title.to_ascii_lowercase();
                        !tl.is_empty()
                            && (tl.contains(&baseline_title)
                                || baseline_title.contains(&tl)
                                || tl.split_whitespace().next()
                                    == baseline_title.split_whitespace().next())
                    };

                    let rt_ok = catch_unwind(AssertUnwindSafe(|| book.export_epub3_bytes()))
                        .ok()
                        .and_then(Result::ok)
                        .is_some_and(|b| b.len() > 100);
                    if rt_ok {
                        total_rt_ok += 1;
                    }

                    rows.push(Row {
                        fmt,
                        status: "OK".to_string(),
                        size_kb,
                        ms,
                        mb_s,
                        sections,
                        words,
                        toc,
                        images,
                        hits,
                        title_ok,
                        rt_ok,
                        note: String::new(),
                    });
                }
                Ok(Err(e)) => {
                    total_err += 1;
                    rows.push(Row {
                        fmt,
                        status: "ERR".to_string(),
                        size_kb,
                        ms,
                        mb_s,
                        sections: 0,
                        words: 0,
                        toc: 0,
                        images: 0,
                        hits: 0,
                        title_ok: false,
                        rt_ok: false,
                        note: e.to_string().chars().take(64).collect(),
                    });
                }
                Err(_) => {
                    total_panic += 1;
                    rows.push(Row {
                        fmt,
                        status: "PANIC".to_string(),
                        size_kb,
                        ms,
                        mb_s,
                        sections: 0,
                        words: 0,
                        toc: 0,
                        images: 0,
                        hits: 0,
                        title_ok: false,
                        rt_ok: false,
                        note: "panicked during parse".to_string(),
                    });
                }
            }
        }

        println!("## `{base}` (keyword: `\"{kw}\"`)\n");
        println!(
            "| Format | Status | Size (KB) | Time (ms) | MB/s | Secs | Words | Word % | TOC | Imgs | Hits | Title | EPUB3 RT | Note |"
        );
        println!(
            "| :--- | :---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |"
        );
        for r in &rows {
            let pct = match (r.status.as_str(), baseline_words) {
                ("OK", Some(bw)) if bw > 0 => {
                    format!("{:.1}%", (r.words as f64 / bw as f64) * 100.0)
                }
                _ => "-".to_string(),
            };
            println!(
                "| `{}` | {} | {:.0} | {:.1} | {:.1} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                r.fmt,
                r.status,
                r.size_kb,
                r.ms,
                r.mb_s,
                r.sections,
                r.words,
                pct,
                r.toc,
                r.images,
                r.hits,
                if r.status == "OK" {
                    if r.title_ok { "✓" } else { "✗" }
                } else {
                    "-"
                },
                if r.status == "OK" {
                    if r.rt_ok { "✓" } else { "✗" }
                } else {
                    "-"
                },
                r.note,
            );
        }
        println!();
    }

    let total = total_ok + total_err + total_panic;
    println!(
        "**Summary**: {total_ok}/{total} parsed OK · {total_rt_ok}/{total_ok} EPUB3 round-trip OK · {total_err} errors · {total_panic} panics"
    );
}
