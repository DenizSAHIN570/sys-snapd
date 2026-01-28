use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use sysinfo::{
    System, SystemExt,
};
use clap::{Parser, Subcommand};
use thiserror::Error;

/// Custom error type for the `sys-snapd` application.
#[derive(Error, Debug)]
enum AppError {
    /// Error variant for standard I/O operations.
    #[error("Failed to read file: {0}")]
    Io(#[from] std::io::Error),
    /// Error variant for TOML parsing failures.
    #[error("Failed to parse TOML config: {0}")]
    Toml(#[from] toml::de::Error),
    /// Error variant for JSON serialization/deserialization failures.
    #[error("Failed to serialize to JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// Error variant for failures during file creation or opening for writing.
    #[error("Failed to open or create file for writing: {0}")]
    FileCreate(String),
    /// Error variant for failures during writing to a file.
    #[error("Failed to write to file: {0}")]
    FileWrite(String),
    /// Error variant indicating that no snapshot is available for anomaly detection.
    #[error("Missing latest snapshot for anomaly detection")]
    MissingSnapshot,
}

/// Represents memory statistics of the system.
#[derive(Serialize, Deserialize, Debug)]
struct MemoryStats {
    /// Total available memory in bytes.
    total: u64,
    /// Free memory in bytes.
    free: u64,
    /// Used memory in bytes.
    used: u64,
    /// Swap memory in bytes.
    swap: u64,
}

/// Represents disk I/O statistics.
#[derive(Serialize, Deserialize, Debug)]
struct DiskStats {
    /// Number of read operations.
    read_ops: u64,
    /// Number of write operations.
    write_ops: u64,
}

/// Represents information about a single process.
#[derive(Serialize, Deserialize, Debug)]
struct ProcessInfo {
    /// Process ID.
    pid: usize,
    /// Name of the process.
    name: String,
    /// CPU usage of the process in percentage.
    cpu_usage: f32,
    /// Memory usage of the process in bytes.
    mem_usage: u64,
}

/// Represents the overall state of the system at a given point in time.
#[derive(Serialize, Deserialize, Debug)]
struct SystemState {
    /// Timestamp when the snapshot was taken.
    timestamp: DateTime<Utc>,
    /// System load average (1, 5, and 15 minutes).
    load_avg: (f64, f64, f64),
    /// Memory usage statistics.
    memory: MemoryStats,
    /// Disk I/O statistics.
    io_stats: DiskStats,
    /// Top processes by CPU or memory usage.
    top_processes: Vec<ProcessInfo>,
}

/// Defines thresholds for anomaly detection.
#[derive(Debug, Deserialize, Clone)]
struct AnomalyThresholds {
    /// CPU usage percentage threshold.
    cpu_percent: f32,
    /// Memory usage threshold in bytes.
    mem_bytes: u64,
}

/// Application configuration loaded from `sys-snapd.toml`.
#[derive(Debug, Deserialize, Clone)]
struct Config {
    /// Duration in seconds for which snapshots are buffered.
    #[serde(default = "default_buffer_seconds")]
    buffer_seconds: usize,
    /// Rate at which snapshots are captured in milliseconds.
    #[serde(default = "default_rate_ms")]
    rate_ms: u64,
    /// Anomaly detection thresholds.
    thresholds: AnomalyThresholds,
}

/// Default value for `buffer_seconds` (10 minutes).
fn default_buffer_seconds() -> usize {
    600 // 10 minutes
}

/// Default value for `rate_ms` (5 seconds).
fn default_rate_ms() -> u64 {
    5000 // 5 seconds
}

impl Default for Config {
    fn default() -> Self {
        Config {
            buffer_seconds: default_buffer_seconds(),
            rate_ms: default_rate_ms(),
            thresholds: AnomalyThresholds {
                cpu_percent: 80.0,
                mem_bytes: 8_000_000_000, // 8GB
            },
        }
    }
}

/// Loads the application configuration from `/etc/sys-snapd.toml` or `sys-snapd.toml`.
///
/// If neither file is found, a default configuration is returned.
///
/// # Errors
///
/// Returns `AppError` if an I/O error occurs (other than `NotFound`) or if TOML parsing fails.
fn load_config() -> Result<Config, AppError> {
    let config_path = "/etc/sys-snapd.toml";
    let config_content = match std::fs::read_to_string(config_path) {
        Ok(content) => content,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("Warning: {} not found. Trying local sys-snapd.toml", config_path);
            match std::fs::read_to_string("sys-snapd.toml") {
                Ok(content) => content,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    eprintln!("Warning: local sys-snapd.toml not found. Using default configuration.");
                    return Ok(Config::default());
                },
                Err(e) => return Err(AppError::Io(e)),
            }
        },
        Err(e) => return Err(AppError::Io(e)),
    };

    toml::from_str(&config_content).map_err(AppError::Toml)
}

/// Manages a ring buffer of `SystemState` snapshots and provides anomaly detection.
struct FlightRecorder {
    /// Circular buffer storing system snapshots.
    buffer: VecDeque<SystemState>,
    /// Maximum number of snapshots the buffer can hold.
    capacity: usize,
    /// `sysinfo` system instance for capturing snapshots.
    sys: System,
    /// Application configuration.
    config: Config,
}

impl FlightRecorder {
    /// Creates a new `FlightRecorder` instance.
    ///
    /// # Arguments
    ///
    /// * `capacity` - The maximum number of snapshots to store in the buffer.
    /// * `config` - The application configuration.
    fn new(capacity: usize, config: Config) -> Self {
        FlightRecorder {
            buffer: VecDeque::with_capacity(capacity),
            capacity,
            sys: System::new_all(),
            config,
        }
    }

    /// Captures a new system snapshot and adds it to the ring buffer.
    ///
    /// If the buffer is full, the oldest snapshot is removed.
    fn tick(&mut self) {
        let snap = self.capture_snapshot();
        if self.buffer.len() == self.capacity {
            self.buffer.pop_front();
        }
        self.buffer.push_back(snap);
    }

    /// Captures the current state of the system using the `sysinfo` crate.
    ///
    /// Populates a `SystemState` struct with timestamp, load average, memory stats,
    /// and a list of top processes.
    fn capture_snapshot(&mut self) -> SystemState {
        self.sys.refresh_all();

        let load_avg = self.sys.load_average();
        let top_processes = self.sys.processes();

        let mut processes = top_processes
            .values()
            .map(|p| ProcessInfo {
                pid: p.pid().as_u32() as usize,
                name: p.name().to_string(),
                cpu_usage: p.cpu_usage(),
                mem_usage: p.memory(),
            })
            .collect::<Vec<_>>();

        processes.sort_by(|a, b| b.cpu_usage.partial_cmp(&a.cpu_usage).unwrap());
        processes.truncate(5);

        SystemState {
            timestamp: Utc::now(),
            load_avg: (load_avg.one, load_avg.five, load_avg.fifteen),
            memory: MemoryStats {
                total: self.sys.total_memory(),
                free: self.sys.free_memory(),
                used: self.sys.used_memory(),
                swap: self.sys.total_swap() - self.sys.free_swap(),
            },
            io_stats: DiskStats {
                read_ops: 0,
                write_ops: 0,
            },
            top_processes: processes,
        }
    }

    /// Detects anomalies in a given `SystemState` snapshot based on configured thresholds.
    ///
    /// # Arguments
    ///
    /// * `snapshot` - The `SystemState` to check for anomalies.
    ///
    /// # Returns
    ///
    /// `true` if an anomaly is detected, `false` otherwise.
    fn detect_anomaly(&self, snapshot: &SystemState) -> bool {
        let high_cpu_threshold = self.config.thresholds.cpu_percent;
        let high_mem_threshold = self.config.thresholds.mem_bytes;

        for process in &snapshot.top_processes {
            if process.cpu_usage > high_cpu_threshold {
                println!("Anomaly detected: High CPU usage by process {} ({}%)", process.name, process.cpu_usage);
                return true;
            }
            if process.mem_usage > high_mem_threshold {
                println!("Anomaly detected: High memory usage by process {} ({} bytes)", process.name, process.mem_usage);
                return true;
            }
        }
        false
    }

    /// Serializes the entire buffer of `SystemState` snapshots to a JSON array
    /// and writes it to a uniquely named file (`crash_dump_[timestamp].json`).
    ///
    /// # Errors
    ///
    /// Returns `AppError` if file creation, JSON serialization, or file writing fails.
    fn flush_to_disk(&self) -> Result<(), AppError> {
        use std::fs::File;
        use std::io::Write;

        let timestamp = Utc::now().format("%Y%m%d%H%M%S").to_string();
        let filename = format!("crash_dump_{}.json", timestamp);
        let mut file = File::create(&filename).map_err(|e| AppError::FileCreate(e.to_string()))?;

        let json = serde_json::to_string_pretty(&self.buffer).map_err(AppError::Json)?;
        file.write_all(json.as_bytes()).map_err(|e| AppError::FileWrite(e.to_string()))?;

        println!("Flushed {} snapshots to {}", self.buffer.len(), filename);
        Ok(())
    }
}

/// Command Line Interface (CLI) structure for `sys-snapd`.
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Cli {
    /// Subcommand to execute.
    #[command(subcommand)]
    command: Commands,
}

/// Available subcommands for `sys-snapd`.
#[derive(Subcommand, Debug)]
enum Commands {
    /// Capture a single system snapshot and print to stdout or a file.
    Snapshot {
        /// Optional output file path to write the snapshot to.
        #[arg(short, long)]
        output: Option<String>,
    },
    /// Run as a background daemon, capturing snapshots and detecting anomalies.
    Daemon,
}

/// Main entry point of the `sys-snapd` application.
///
/// Parses CLI arguments, loads configuration, and executes either the
/// snapshot command or starts the daemon (flight recorder).
///
/// # Errors
///
/// Returns `AppError` if any underlying operation fails.
#[tokio::main]
async fn main() -> Result<(), AppError> {
    let cli = Cli::parse();
    let config = load_config()?;

    match &cli.command {
        Commands::Snapshot { output } => {
            use std::fs::OpenOptions;
            use std::io::Write;

            let capacity = config.buffer_seconds * 1000 / (config.rate_ms as usize);
            let mut recorder = FlightRecorder::new(capacity, config.clone());

            let snap = recorder.capture_snapshot();
            let json = serde_json::to_string_pretty(&snap)?;

            if let Some(path) = output {
                let mut file = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .map_err(|e| AppError::FileCreate(e.to_string()))?;
                writeln!(file, "{}\n", json).map_err(|e| AppError::FileWrite(e.to_string()))?;
                println!("Snapshot written to {}", path);
            } else {
                println!("{}", json);
            }
        }
        Commands::Daemon => {
            println!("Running in daemon mode...");
            let capacity = config.buffer_seconds * 1000 / (config.rate_ms as usize);
            let mut recorder = FlightRecorder::new(capacity, config.clone());

            let interval = tokio::time::Duration::from_millis(config.rate_ms);

            loop {
                recorder.tick();
                if let Some(latest_snapshot) = recorder.buffer.back() {
                    if recorder.detect_anomaly(latest_snapshot) {
                        recorder.flush_to_disk()?;
                    }
                }
                tokio::time::sleep(interval).await;
            }
        }
    }
    Ok(())
}

mod tests;
