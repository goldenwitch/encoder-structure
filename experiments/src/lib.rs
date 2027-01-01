//! What the experiments have in common: running many streams side by side, and writing tables.

use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

/// Runs every job, as many at a time as the machine has cores. Results keep the order of the jobs,
/// so a table is the same however many cores wrote it.
pub fn run_all<J: Sync, R: Send>(jobs: &[J], run: impl Fn(&J) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let finished = AtomicUsize::new(0);
    let done: Vec<Mutex<Option<R>>> = jobs.iter().map(|_| Mutex::new(None)).collect();
    let workers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(jobs.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let i = next.fetch_add(1, Ordering::Relaxed)
                    && let Some(job) = jobs.get(i)
                {
                    let result = run(job);
                    *done[i].lock().expect("a job failed") = Some(result);
                    eprint!(
                        "\r{} of {}   ",
                        finished.fetch_add(1, Ordering::Relaxed) + 1,
                        jobs.len()
                    );
                }
            });
        }
    });
    eprintln!();
    done.into_iter()
        .map(|r| {
            r.into_inner()
                .expect("a job failed")
                .expect("every job ran")
        })
        .collect()
}

/// A table of results, one line per stream, saved as tab-separated text.
pub struct Table {
    name: &'static str,
    text: String,
}

impl Table {
    pub fn new(name: &'static str, columns: &[&str]) -> Self {
        Self {
            name,
            text: columns.join("\t") + "\n",
        }
    }

    pub fn line(&mut self, cells: &[&dyn std::fmt::Display]) {
        for (i, cell) in cells.iter().enumerate() {
            let gap = if i == 0 { "" } else { "\t" };
            write!(self.text, "{gap}{cell}").expect("writing to a string");
        }
        self.text.push('\n');
    }

    pub fn save(&self) -> io::Result<PathBuf> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("results");
        fs::create_dir_all(&folder)?;
        let path = folder.join(self.name).with_extension("tsv");
        fs::write(&path, &self.text)?;
        Ok(path)
    }
}

/// A share as a percentage with one digit, such as 12.5.
pub fn percent(share: f64) -> String {
    format!("{:.1}", 100.0 * share)
}
