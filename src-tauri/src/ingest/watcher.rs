use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use notify::{Config, Event, EventKind as NotifyKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::adapters;
use crate::core::event::AgentKind;
use crate::core::session::TelemetryHub;

#[derive(Debug, Clone)]
struct WatchRoot {
    agent: AgentKind,
    root: PathBuf,
}

pub struct TranscriptWatcher {
    _watcher: Option<RecommendedWatcher>,
    roots: Vec<WatchRoot>,
    offsets: Arc<Mutex<HashMap<PathBuf, u64>>>,
    hub: Arc<TelemetryHub>,
}

impl TranscriptWatcher {
    pub fn start(hub: Arc<TelemetryHub>) -> Self {
        let mut roots = Vec::new();
        for adapter in adapters::all_adapters() {
            for dir in adapter.watch_dirs() {
                if dir.exists() {
                    roots.push(WatchRoot {
                        agent: adapter.kind(),
                        root: dir,
                    });
                }
            }
        }

        // Pre-seed offsets of existing transcript files so we only tail NEW lines in real time
        let offsets: Arc<Mutex<HashMap<PathBuf, u64>>> = Arc::new(Mutex::new(HashMap::new()));
        {
            let mut map = offsets.lock().unwrap();
            for wr in &roots {
                seed_existing_files(&wr.root, &mut map, 0);
            }
        }

        let roots_for_cb = roots.clone();
        let offsets_for_cb = Arc::clone(&offsets);
        let hub_for_cb = Arc::clone(&hub);

        let watcher_res = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                let Ok(event) = res else { return };
                if !matches!(
                    event.kind,
                    NotifyKind::Modify(_) | NotifyKind::Create(_) | NotifyKind::Any
                ) {
                    return;
                }

                for path in event.paths {
                    if !is_transcript_file(&path) {
                        continue;
                    }
                    let Some(agent) = resolve_agent_for_path(&path, &roots_for_cb) else {
                        continue;
                    };
                    read_new_lines(agent, &path, &offsets_for_cb, &hub_for_cb);
                }
            },
            Config::default(),
        );

        let watcher = match watcher_res {
            Ok(mut w) => {
                for wr in &roots {
                    if let Err(e) = w.watch(&wr.root, RecursiveMode::Recursive) {
                        tracing::warn!("Failed to watch {:?}: {e}", wr.root);
                    } else {
                        tracing::info!(
                            "Watching {} transcripts at {:?}",
                            wr.agent.display_name(),
                            wr.root
                        );
                    }
                }
                Some(w)
            }
            Err(e) => {
                tracing::error!("Failed to create transcript file watcher: {e}");
                None
            }
        };

        // Hybrid safety net: lightweight 1.2s sweep for recently-modified transcript files.
        // Prevents macOS FSEvents misses when agents create nested brand-new session directories.
        let roots_poll = roots.clone();
        let offsets_poll = Arc::clone(&offsets);
        let hub_poll = Arc::clone(&hub);
        tauri::async_runtime::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(1200));
            loop {
                ticker.tick().await;
                let roots_c = roots_poll.clone();
                let offsets_c = Arc::clone(&offsets_poll);
                let hub_c = Arc::clone(&hub_poll);
                let _ = tokio::task::spawn_blocking(move || {
                    let cutoff = SystemTime::now()
                        .checked_sub(Duration::from_secs(180))
                        .unwrap_or(SystemTime::UNIX_EPOCH);
                    for wr in &roots_c {
                        sweep_recent_files(wr.agent, &wr.root, cutoff, &offsets_c, &hub_c, 0);
                    }
                })
                .await;
            }
        });

        Self {
            _watcher: watcher,
            roots,
            offsets,
            hub,
        }
    }

    pub fn is_watching(&self, agent: AgentKind) -> bool {
        self.roots.iter().any(|r| r.agent == agent)
    }

    /// Trigger an immediate incremental read for a specific transcript file (e.g. from Hook payload)
    pub fn tail_now(&self, agent: AgentKind, path: &Path) {
        if path.exists() && is_transcript_file(path) {
            read_new_lines(agent, path, &self.offsets, &self.hub);
        }
    }
}

fn is_transcript_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    if ext == "jsonl" {
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            if name == "transcript_full.jsonl" {
                return false;
            }
        }
        return true;
    }
    false
}

fn resolve_agent_for_path(path: &Path, roots: &[WatchRoot]) -> Option<AgentKind> {
    roots
        .iter()
        .find(|wr| path.starts_with(&wr.root))
        .map(|wr| wr.agent)
}

fn seed_existing_files(dir: &Path, offsets: &mut HashMap<PathBuf, u64>, depth: usize) {
    if depth > 5 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            seed_existing_files(&path, offsets, depth + 1);
        } else if is_transcript_file(&path) {
            if let Ok(meta) = fs::metadata(&path) {
                offsets.insert(path, meta.len());
            }
        }
    }
}

fn sweep_recent_files(
    agent: AgentKind,
    dir: &Path,
    cutoff: SystemTime,
    offsets: &Arc<Mutex<HashMap<PathBuf, u64>>>,
    hub: &Arc<TelemetryHub>,
    depth: usize,
) {
    if depth > 5 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            // Skip very old subdirectories except root-level date/project buckets
            if depth >= 2 {
                if let Ok(modified) = meta.modified() {
                    if modified < cutoff {
                        continue;
                    }
                }
            }
            sweep_recent_files(agent, &path, cutoff, offsets, hub, depth + 1);
        } else if is_transcript_file(&path) {
            if let Ok(modified) = meta.modified() {
                if modified >= cutoff {
                    read_new_lines(agent, &path, offsets, hub);
                }
            }
        }
    }
}

fn read_new_lines(
    agent: AgentKind,
    path: &Path,
    offsets: &Arc<Mutex<HashMap<PathBuf, u64>>>,
    hub: &Arc<TelemetryHub>,
) {
    let Ok(meta) = fs::metadata(path) else {
        return;
    };
    let file_len = meta.len();

    let start_offset = {
        let map = offsets.lock().unwrap();
        let prev = map.get(path).copied().unwrap_or(0);
        if file_len < prev {
            0
        } else if file_len == prev {
            return;
        } else {
            prev
        }
    };

    let Ok(mut file) = File::open(path) else {
        return;
    };
    if file.seek(SeekFrom::Start(start_offset)).is_err() {
        return;
    }

    let mut reader = BufReader::new(file);
    let mut line = String::new();
    let mut bytes_read = 0u64;

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(n) => {
                if !line.ends_with('\n') {
                    break;
                }
                bytes_read += n as u64;
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    let events = adapters::parse_transcript_line(agent, path, trimmed);
                    for ev in events {
                        hub.ingest(ev);
                    }
                }
            }
            Err(_) => break,
        }
    }

    if bytes_read > 0 {
        let mut map = offsets.lock().unwrap();
        map.insert(path.to_path_buf(), start_offset + bytes_read);
    }
}
