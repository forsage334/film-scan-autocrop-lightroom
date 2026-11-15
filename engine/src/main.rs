use autocrop::{detect, overlay, Detection, Options};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Parser)]
#[command(name = "autocrop", version, about = "Local film-frame detector")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Detect the frame in every image listed in a manifest.
    Detect {
        /// JSON: {"options": {...}, "images": [{"id": "...", "path": "..."}]}
        #[arg(long)]
        manifest: PathBuf,
        /// Where to write the JSON results.
        #[arg(long)]
        out: PathBuf,
        /// Optional folder for overlay PNGs showing each detection.
        #[arg(long)]
        debug_dir: Option<PathBuf>,
        /// Number of worker threads (default: one per core, at most 8).
        #[arg(long)]
        threads: Option<usize>,
    },
}

#[derive(Deserialize)]
struct Manifest {
    #[serde(default)]
    options: Options,
    images: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    path: PathBuf,
}

#[derive(Serialize)]
struct Output {
    results: Vec<Entry>,
}

#[derive(Serialize)]
struct Entry {
    id: String,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    detection: Option<Detection>,
}

fn main() {
    let cli = Cli::parse();
    let Cmd::Detect {
        manifest,
        out,
        debug_dir,
        threads,
    } = cli.cmd;
    if let Err(e) = run(&manifest, &out, debug_dir.as_deref(), threads) {
        eprintln!("autocrop: {e}");
        std::process::exit(1);
    }
}

/// Analyses one image. A failure (unreadable file, or a bug that panics) only affects
/// this image: it becomes an error entry and the rest of the batch carries on.
fn process(item: &Item, opts: &Options, debug: Option<&Path>) -> Entry {
    let fail = |msg: String| Entry {
        id: item.id.clone(),
        ok: false,
        error: Some(msg),
        detection: None,
    };
    let img = match image::open(&item.path) {
        Ok(img) => img,
        Err(e) => return fail(e.to_string()),
    };
    match catch_unwind(AssertUnwindSafe(|| {
        let d = detect(&img, opts);
        if let Some(dir) = debug {
            let name = format!("{}.png", item.id.replace(['/', '\\'], "_"));
            let _ = overlay(&img, opts, &d).save(dir.join(name));
        }
        d
    })) {
        Ok(d) => Entry {
            id: item.id.clone(),
            ok: true,
            error: None,
            detection: Some(d),
        },
        Err(_) => fail("detection failed unexpectedly on this image".to_string()),
    }
}

fn run(
    manifest: &Path,
    out: &Path,
    debug: Option<&Path>,
    threads: Option<usize>,
) -> Result<(), String> {
    let text = std::fs::read_to_string(manifest).map_err(|e| format!("reading manifest: {e}"))?;
    let m: Manifest = serde_json::from_str(&text).map_err(|e| format!("parsing manifest: {e}"))?;
    if let Some(d) = debug {
        std::fs::create_dir_all(d).map_err(|e| format!("creating debug dir: {e}"))?;
    }

    let n = m.images.len();
    let workers = threads
        .or_else(|| {
            std::thread::available_parallelism()
                .ok()
                .map(|p| p.get().min(8))
        })
        .unwrap_or(2)
        .clamp(1, n.max(1));
    let results: Mutex<Vec<Option<Entry>>> = Mutex::new((0..n).map(|_| None).collect());
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= n {
                    break;
                }
                let entry = process(&m.images[i], &m.options, debug);
                if let Ok(mut r) = results.lock() {
                    r[i] = Some(entry);
                }
            });
        }
    });

    let results: Vec<Entry> = results
        .into_inner()
        .map_err(|_| "internal error".to_string())?
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            e.unwrap_or_else(|| Entry {
                id: m.images[i].id.clone(),
                ok: false,
                error: Some("not processed".to_string()),
                detection: None,
            })
        })
        .collect();
    let json = serde_json::to_string_pretty(&Output { results }).map_err(|e| e.to_string())?;
    std::fs::write(out, json).map_err(|e| format!("writing output: {e}"))
}
