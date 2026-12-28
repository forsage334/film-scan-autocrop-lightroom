use autocrop::{detect_with_report, overlay, Detection, Options};
use clap::{Parser, Subcommand};
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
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
        /// Prints: also write what was measured on every image into this text file. Images appear
        /// under their ids; the file contains numbers and colours, no paths.
        #[arg(long)]
        report: Option<PathBuf>,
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
    #[serde(skip)]
    report: Option<String>,
}

fn main() {
    let cli = Cli::parse();
    let Cmd::Detect {
        manifest,
        out,
        debug_dir,
        report,
        threads,
    } = cli.cmd;
    if let Err(e) = run(
        &manifest,
        &out,
        debug_dir.as_deref(),
        report.as_deref(),
        threads,
    ) {
        eprintln!("autocrop: {e}");
        std::process::exit(1);
    }
}

/// Images that take more memory than this are analysed one after the other.
const BIG: u64 = 250 << 20;
static ONE_BIG: Mutex<()> = Mutex::new(());

/// Opens an image file. The format is taken from the content: scanner software is not always
/// careful with names. The memory limit allows for 16-bit scans of a full page at 1200 dpi.
fn open(path: &Path) -> Result<impl ImageDecoder, String> {
    let mut reader = ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(3 << 30);
    reader.limits(limits);
    reader.into_decoder().map_err(|e| e.to_string())
}

/// Analyses one image. A failure (unreadable file, or a bug that panics) only affects
/// this image: it becomes an error entry and the rest of the batch carries on.
fn process(item: &Item, opts: &Options, debug: Option<&Path>, report: bool) -> Entry {
    let fail = |msg: String| Entry {
        id: item.id.clone(),
        ok: false,
        report: report.then(|| format!("{}\nnot analysed: {msg}\n", item.id)),
        error: Some(msg),
        detection: None,
    };
    // Very big scans are held in memory one at a time.
    let mut _turn = None;
    let opened = open(&item.path).and_then(|decoder| {
        if decoder.total_bytes() > BIG {
            _turn = Some(ONE_BIG.lock().unwrap_or_else(|e| e.into_inner()));
        }
        DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())
    });
    let img = match opened {
        Ok(img) => img,
        Err(e) => return fail(e),
    };
    match catch_unwind(AssertUnwindSafe(|| {
        let mut text = String::new();
        let d = detect_with_report(&img, opts, report.then_some(&mut text));
        if let Some(dir) = debug {
            let name = format!("{}.png", item.id.replace(['/', '\\'], "_"));
            let _ = overlay(&img, opts, &d).save(dir.join(name));
        }
        (d, text)
    })) {
        Ok((d, text)) => Entry {
            id: item.id.clone(),
            ok: true,
            error: None,
            report: report.then(|| {
                format!(
                    "{}\n{} x {} px, {:?}, confidence {:.2}{}\n{text}",
                    item.id,
                    img.width(),
                    img.height(),
                    img.color(),
                    d.confidence,
                    if d.clean { ", no white edge" } else { "" },
                )
            }),
            detection: Some(d),
        },
        Err(_) => fail("detection failed unexpectedly on this image".to_string()),
    }
}

fn run(
    manifest: &Path,
    out: &Path,
    debug: Option<&Path>,
    report: Option<&Path>,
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
                let entry = process(&m.images[i], &m.options, debug, report.is_some());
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
                report: None,
            })
        })
        .collect();
    if let Some(path) = report {
        let text: Vec<&str> = results.iter().filter_map(|e| e.report.as_deref()).collect();
        std::fs::write(path, text.join("\n")).map_err(|e| format!("writing report: {e}"))?;
    }
    let json = serde_json::to_string_pretty(&Output { results }).map_err(|e| e.to_string())?;
    std::fs::write(out, json).map_err(|e| format!("writing output: {e}"))
}
