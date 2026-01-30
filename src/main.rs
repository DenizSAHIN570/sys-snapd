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
    /// Error variant for journalctl log capture failures.
    #[error("Failed to capture logs via journalctl: {0}")]
    Journalctl(String),
    /// Error variant for network stats parsing failures.
    #[error("Failed to parse network stats: {0}")]
    NetworkStats(String),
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

/// Represents network interface statistics.
#[derive(Serialize, Deserialize, Debug)]
struct NetworkStats {
    /// Statistics for each network interface.
    interfaces: Vec<InterfaceStats>,
}

/// Represents statistics for a single network interface.
#[derive(Serialize, Deserialize, Debug)]
struct InterfaceStats {
    /// Interface name (e.g., "eth0", "wlan0").
    name: String,
    /// Total bytes sent.
    bytes_sent: u64,
    /// Total bytes received.
    bytes_recv: u64,
    /// Total packets sent.
    packets_sent: u64,
    /// Total packets received.
    packets_recv: u64,
}

/// Represents a single log entry.
#[derive(Serialize, Deserialize, Debug)]
struct LogEntry {
    /// Timestamp of the log entry.
    timestamp: DateTime<Utc>,
    /// Log source (e.g., "kernel", "systemd", "ssh").
    source: String,
    /// Log priority level (e.g., "error", "warning", "info").
    priority: String,
    /// Log message content.
    message: String,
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
    /// Full command line (for standard/advanced mode).
    command: Option<String>,
    /// User ID of the process owner (for standard/advanced mode).
    user_id: Option<u32>,
    /// Parent process ID (for standard/advanced mode).
    parent_pid: Option<usize>,
    /// Process state (for standard/advanced mode).
    state: Option<String>,
    /// Number of threads (for standard/advanced mode).
    threads: Option<usize>,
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
    /// Network statistics (for lite/standard/advanced mode).
    network_stats: Option<NetworkStats>,
    /// All running processes (for standard/advanced mode).
    all_processes: Option<Vec<ProcessInfo>>,
    /// System log entries (for advanced mode).
    log_entries: Option<Vec<LogEntry>>,
}

/// Defines thresholds for anomaly detection.
#[derive(Debug, Deserialize, Clone)]
struct AnomalyThresholds {
    /// CPU usage percentage threshold.
    cpu_percent: f32,
    /// Memory usage threshold in bytes.
    mem_bytes: u64,
}

/// Capture mode for system snapshots.
#[derive(Debug, Deserialize, Clone, PartialEq)]
enum CaptureMode {
    /// Lite mode: basic CPU, memory, disk I/O, and network stats.
    #[serde(rename = "lite")]
    Lite,
    /// Standard mode: lite mode plus all running processes.
    #[serde(rename = "standard")]
    Standard,
    /// Advanced mode: standard mode plus system logs.
    #[serde(rename = "advanced")]
    Advanced,
}

impl Default for CaptureMode {
    fn default() -> Self {
        CaptureMode::Standard
    }
}

/// Log capture settings for advanced mode.
#[derive(Debug, Deserialize, Clone)]
struct LogSettings {
    /// Number of seconds of logs to capture.
    #[serde(default = "default_log_seconds")]
    seconds_to_capture: u64,
}

impl Default for LogSettings {
    fn default() -> Self {
        LogSettings {
            seconds_to_capture: default_log_seconds(),
        }
    }
}

/// Compression mode for crash dumps.
#[derive(Debug, Deserialize, Clone, PartialEq)]
enum CompressionMode {
    /// Always compress crash dumps.
    #[serde(rename = "always")]
    Always,
    /// Never compress crash dumps.
    #[serde(rename = "never")]
    Never,
    /// Compress when approaching disk limits.
    #[serde(rename = "auto")]
    Auto,
}

impl Default for CompressionMode {
    fn default() -> Self {
        CompressionMode::Auto
    }
}

/// Action to take when crash dump exceeds size limit.
#[derive(Debug, Deserialize, Clone, PartialEq)]
enum SizeLimitAction {
    /// Remove oldest snapshots to fit within limit.
    #[serde(rename = "truncate")]
    Truncate,
    /// Stop daemon when size limit exceeded.
    #[serde(rename = "stop")]
    Stop,
    /// Compress to fit within limit.
    #[serde(rename = "compress")]
    Compress,
}

impl Default for SizeLimitAction {
    fn default() -> Self {
        SizeLimitAction::Truncate
    }
}

/// Flush behavior on shutdown.
#[derive(Debug, Deserialize, Clone, PartialEq)]
enum FlushOnShutdown {
    /// Always flush buffer before exit.
    #[serde(rename = "always")]
    Always,
    /// Only flush if recent anomaly detected.
    #[serde(rename = "if_anomalous")]
    IfAnomalous,
    /// Never flush on shutdown.
    #[serde(rename = "never")]
    Never,
}

impl Default for FlushOnShutdown {
    fn default() -> Self {
        FlushOnShutdown::Always
    }
}

/// Log level for daemon state logging.
#[derive(Debug, Deserialize, Clone, PartialEq)]
enum LogLevel {
    #[serde(rename = "error")]
    Error,
    #[serde(rename = "warn")]
    Warn,
    #[serde(rename = "info")]
    Info,
    #[serde(rename = "debug")]
    Debug,
}

impl Default for LogLevel {
    fn default() -> Self {
        LogLevel::Info
    }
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
    /// Capture mode (lite, standard, advanced).
    #[serde(default)]
    mode: CaptureMode,
    /// Anomaly detection thresholds.
    thresholds: AnomalyThresholds,
    /// Log settings (for advanced mode).
    #[serde(default)]
    logs: LogSettings,
    /// Maximum crash dump size in bytes.
    #[serde(default = "default_max_crash_dump_size")]
    max_crash_dump_size: u64,
    /// Action to take when crash dump exceeds size limit.
    #[serde(default)]
    size_limit_action: SizeLimitAction,
    /// Compression mode for crash dumps.
    #[serde(default)]
    compression: CompressionMode,
    /// Compression level (1-9, where 1 is fastest and 9 is best).
    #[serde(default = "default_compression_level")]
    compression_level: u32,
    /// Flush behavior on shutdown.
    #[serde(default)]
    flush_on_shutdown: FlushOnShutdown,
    /// Enable daemon state logging.
    #[serde(default = "default_log_daemon_state")]
    log_daemon_state: bool,
    /// Log level for daemon state logging.
    #[serde(default)]
    log_level: LogLevel,
}

/// Default value for `buffer_seconds` (10 minutes).
fn default_buffer_seconds() -> usize {
    600 // 10 minutes
}

/// Default value for `rate_ms` (5 seconds).
fn default_rate_ms() -> u64 {
    5000 // 5 seconds
}

/// Default value for log seconds to capture (30 seconds).
fn default_log_seconds() -> u64 {
    30 // 30 seconds
}

/// Default value for max crash dump size (100MB).
fn default_max_crash_dump_size() -> u64 {
    100 * 1024 * 1024 // 100MB
}

/// Default value for compression level (6 for gzip).
fn default_compression_level() -> u32 {
    6
}

/// Default value for log_daemon_state.
fn default_log_daemon_state() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            buffer_seconds: default_buffer_seconds(),
            rate_ms: default_rate_ms(),
            mode: CaptureMode::default(),
            thresholds: AnomalyThresholds {
                cpu_percent: 80.0,
                mem_bytes: 8_000_000_000, // 8GB
            },
            logs: LogSettings::default(),
            max_crash_dump_size: default_max_crash_dump_size(),
            size_limit_action: SizeLimitAction::default(),
            compression: CompressionMode::default(),
            compression_level: default_compression_level(),
            flush_on_shutdown: FlushOnShutdown::default(),
            log_daemon_state: default_log_daemon_state(),
            log_level: LogLevel::default(),
        }
    }
}

/// Reads daemon state from state file.
fn read_daemon_state() -> Option<DaemonState> {
    let state_path = "/var/run/sys-snapd.state";
    
    #[cfg(target_os = "linux")]
    {
        if let Ok(content) = std::fs::read_to_string(state_path) {
            if let Ok(state) = serde_json::from_str(&content) {
                return Some(state);
            }
        }
    }
    
    #[cfg(not(target_os = "linux"))]
    {
        return None;
    }
    
    None
}

/// Validates that a path is safe and doesn't contain path traversal.
fn validate_path(path: &str) -> Result<(), AppError> {
    if path.contains("..") {
        return Err(AppError::FileCreate(format!("Path traversal not allowed: {}", path)));
    }
    
    let path_obj = std::path::Path::new(path);
    
    let parent = match path_obj.parent() {
        Some(p) => p,
        None => std::path::Path::new("."),
    };
    
    if !parent.as_os_str().is_empty() && !parent.exists() {
        return Err(AppError::FileCreate(format!("Directory does not exist: {}", parent.display())));
    }
    
    Ok(())
}

/// Loads the application configuration from an explicit path, `/etc/sys-snapd.toml`, or `sys-snapd.toml`.
///
/// If no path is provided, it checks `/etc/sys-snapd.toml` then local `sys-snapd.toml`.
/// If neither file is found, a default configuration is returned.
///
/// # Errors
///
/// Returns `AppError` if an I/O error occurs (other than `NotFound`) or if TOML parsing fails.
fn load_config(config_path: Option<&str>) -> Result<Config, AppError> {
    let config_content = if let Some(path) = config_path {
        validate_path(path)?;
        match std::fs::read_to_string(path) {
            Ok(content) => content,
            Err(e) => {
                eprintln!("Error: Failed to read config file '{}': {}", path, e);
                return Err(AppError::Io(e));
            }
        }
    } else {
        let system_path = "/etc/sys-snapd.toml";
        match std::fs::read_to_string(system_path) {
            Ok(content) => content,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                eprintln!("Warning: {} not found. Trying local sys-snapd.toml", system_path);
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
        }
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
    /// Current capture mode.
    mode: CaptureMode,
    /// Daemon uptime in seconds.
    uptime_seconds: u64,
    /// Timestamp of last anomaly detection.
    last_anomaly: Option<DateTime<Utc>>,
    /// Number of ticks performed.
    tick_count: u64,
}

/// Represents daemon state for status command.
#[derive(Serialize, Deserialize, Debug)]
struct DaemonState {
    /// Daemon process ID.
    pid: u32,
    /// Uptime in seconds.
    uptime_seconds: u64,
    /// Buffer capacity in snapshots.
    buffer_capacity: usize,
    /// Buffer usage in snapshots.
    buffer_used: usize,
    /// Last anomaly timestamp (if any).
    last_anomaly: Option<DateTime<Utc>>,
    /// Current capture mode.
    capture_mode: String,
    /// Configuration file path.
    config_path: String,
}

impl FlightRecorder {
    /// Creates a new `FlightRecorder` instance.
    ///
    /// # Arguments
    ///
    /// * `capacity` - The maximum number of snapshots to store in the buffer.
    /// * `config` - The application configuration.
    /// * `mode` - The capture mode to use.
    fn new(capacity: usize, config: Config, mode: CaptureMode) -> Self {
        FlightRecorder {
            buffer: VecDeque::with_capacity(capacity),
            capacity,
            sys: System::new_all(),
            config,
            mode,
            uptime_seconds: 0,
            last_anomaly: None,
            tick_count: 0,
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
        self.tick_count += 1;
        self.uptime_seconds += self.config.rate_ms / 1000;
        
        self.log_daemon_state_if_needed();
    }

    /// Logs daemon state information based on log level configuration.
    fn log_daemon_state_if_needed(&self) {
        if !self.config.log_daemon_state {
            return;
        }
        
        let should_log = match self.config.log_level {
            LogLevel::Debug => self.tick_count % 100 == 0,
            LogLevel::Info => self.tick_count % 500 == 0,
            LogLevel::Warn => false,
            LogLevel::Error => false,
        };
        
        if should_log {
            let buffer_percent = (self.buffer.len() as f64 / self.capacity as f64) * 100.0;
            let mode_str = match self.mode {
                CaptureMode::Lite => "lite",
                CaptureMode::Standard => "standard",
                CaptureMode::Advanced => "advanced",
            };
            println!("[{}] Buffer at {:.1}% capacity ({} / {} snapshots), uptime: {}s, mode: {}",
                chrono::Utc::now().format("%Y-%m-%d %H:%M:%S"),
                buffer_percent,
                self.buffer.len(),
                self.capacity,
                self.uptime_seconds,
                mode_str
            );
        }
    }

    /// Calculates the estimated size of the current buffer in bytes.
    fn calculate_buffer_size(&self) -> u64 {
        serde_json::to_string(&self.buffer)
            .map(|s| s.as_bytes().len() as u64)
            .unwrap_or(0)
    }

    /// Truncates the buffer if it exceeds the configured size limit.
    ///
    /// Returns the number of snapshots removed.
    fn truncate_buffer_if_needed(&mut self) -> usize {
        let buffer_size = self.calculate_buffer_size();
        
        if buffer_size <= self.config.max_crash_dump_size {
            return 0;
        }
        
        let min_buffer_size = std::cmp::max(10, self.capacity / 10);
        let mut removed_count = 0;
        
        while self.buffer.len() > min_buffer_size {
            self.buffer.pop_front();
            removed_count += 1;
        }
        
        if removed_count > 0 && self.config.log_daemon_state {
            println!("[{}] Truncating buffer: removed {} oldest snapshots to fit within {} byte limit",
                chrono::Utc::now().format("%Y-%m-%d %H:%M:%S"),
                removed_count,
                self.config.max_crash_dump_size
            );
        }
        
        removed_count
    }

    /// Captures the current state of the system using the `sysinfo` crate.
    ///
    /// Populates a `SystemState` struct with data based on the current capture mode.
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
                command: None,
                user_id: None,
                parent_pid: None,
                state: None,
                threads: None,
            })
            .collect::<Vec<_>>();

        processes.sort_by(|a, b| b.cpu_usage.partial_cmp(&a.cpu_usage).unwrap());
        processes.truncate(5);

        let mut state = SystemState {
            timestamp: Utc::now(),
            load_avg: (load_avg.one, load_avg.five, load_avg.fifteen),
            memory: MemoryStats {
                total: self.sys.total_memory(),
                free: self.sys.free_memory(),
                used: self.sys.used_memory(),
                swap: self.sys.total_swap() - self.sys.free_swap(),
            },
            io_stats: self.capture_disk_io(),
            top_processes: processes,
            network_stats: None,
            all_processes: None,
            log_entries: None,
        };

        match self.mode {
            CaptureMode::Lite => {
                state.network_stats = self.capture_network_stats();
            },
            CaptureMode::Standard => {
                state.network_stats = self.capture_network_stats();
                state.all_processes = Some(self.capture_all_processes());
            },
            CaptureMode::Advanced => {
                state.network_stats = self.capture_network_stats();
                state.all_processes = Some(self.capture_all_processes());
                state.log_entries = Some(self.capture_logs());
            },
        }

        state
    }

    /// Captures disk I/O statistics.
    ///
    /// Parses `/proc/diskstats` on Linux to get read/write operations.
    /// Returns placeholder values on other platforms.
    fn capture_disk_io(&self) -> DiskStats {
        #[cfg(target_os = "linux")]
        {
            if let Ok(content) = std::fs::read_to_string("/proc/diskstats") {
                let mut read_ops = 0u64;
                let mut write_ops = 0u64;
                for line in content.lines() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 6 {
                        read_ops += parts[3].parse::<u64>().unwrap_or(0);
                        write_ops += parts[7].parse::<u64>().unwrap_or(0);
                    }
                }
                return DiskStats { read_ops, write_ops };
            }
        }
        DiskStats { read_ops: 0, write_ops: 0 }
    }

    /// Captures network interface statistics.
    ///
    /// Parses `/proc/net/dev` on Linux to get network stats.
    /// Returns None on failure or unsupported platforms.
    fn capture_network_stats(&self) -> Option<NetworkStats> {
        #[cfg(target_os = "linux")]
        {
            if let Ok(content) = std::fs::read_to_string("/proc/net/dev") {
                let mut interfaces = Vec::new();
                for line in content.lines().skip(2) {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 17 {
                        if let Some(name_end) = parts[0].find(':') {
                            let name = parts[0][..name_end].to_string();
                            let bytes_recv = parts[1].parse().ok()?;
                            let packets_recv = parts[2].parse().ok()?;
                            let bytes_sent = parts[9].parse().ok()?;
                            let packets_sent = parts[10].parse().ok()?;
                            interfaces.push(InterfaceStats {
                                name,
                                bytes_recv,
                                packets_recv,
                                bytes_sent,
                                packets_sent,
                            });
                        }
                    }
                }
                return Some(NetworkStats { interfaces });
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            return None;
        }
        None
    }

    /// Captures all running processes with detailed information.
    ///
    /// Returns a vector of ProcessInfo with all fields populated.
    fn capture_all_processes(&self) -> Vec<ProcessInfo> {
        self.sys.processes()
            .values()
            .map(|p| ProcessInfo {
                pid: p.pid().as_u32() as usize,
                name: p.name().to_string(),
                cpu_usage: p.cpu_usage(),
                mem_usage: p.memory(),
                command: Some(p.cmd().join(" ")),
                user_id: Some(p.user_id().unwrap_or(0)),
                parent_pid: Some(p.parent().map(|p| p.as_u32() as usize).unwrap_or(0)),
                state: Some(format!("{:?}", p.status())),
                threads: None, // sysinfo 0.30 doesn't expose thread count directly
            })
            .collect()
    }

    /// Captures system logs using journalctl.
    ///
    /// Returns log entries for the configured time period.
    /// Returns empty vector on failure or unsupported platforms.
    fn capture_logs(&self) -> Vec<LogEntry> {
        #[cfg(target_os = "linux")]
        {
            let seconds = self.config.logs.seconds_to_capture;
            let output = std::process::Command::new("journalctl")
                .args(["-o", "json", "--since", &format!("{} seconds ago", seconds)])
                .output();

            if let Ok(result) = output {
                if result.status.success() {
                    let logs: Vec<LogEntry> = String::from_utf8_lossy(&result.stdout)
                        .lines()
                        .filter_map(|line| {
                            if let Ok(value) = serde_json::from_str::<serde_json::Value>(line) {
                                let timestamp = value.get("__REALTIME_TIMESTAMP")
                                    .and_then(|v| v.as_u64())
                                    .and_then(|micros| {
                                        DateTime::from_timestamp((micros / 1_000_000) as i64, ((micros % 1_000_000) * 1000) as u32)
                                    })
                                    .unwrap_or_else(Utc::now);
                                let source = value.get("_SYSTEMD_UNIT")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("unknown")
                                    .to_string();
                                let priority = value.get("PRIORITY")
                                    .and_then(|v| v.as_i64())
                                    .map(|p| match p {
                                        0..=2 => "error",
                                        3..=4 => "warning",
                                        _ => "info",
                                    })
                                    .unwrap_or("info")
                                    .to_string();
                                let message = value.get("MESSAGE")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                Some(LogEntry { timestamp, source, priority, message })
                            } else {
                                None
                            }
                        })
                        .collect();
                    return logs;
                }
            }
            return Vec::new();
        }
        #[cfg(not(target_os = "linux"))]
        {
            return Vec::new();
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
    fn detect_anomaly(&mut self, snapshot: &SystemState) -> bool {
        let high_cpu_threshold = self.config.thresholds.cpu_percent;
        let high_mem_threshold = self.config.thresholds.mem_bytes;

        for process in &snapshot.top_processes {
            if process.cpu_usage > high_cpu_threshold {
                let now = Utc::now();
                self.last_anomaly = Some(now);
                println!("[{}] Anomaly detected: High CPU usage by process {} ({}%)",
                    now.format("%Y-%m-%d %H:%M:%S"),
                    process.name,
                    process.cpu_usage
                );
                return true;
            }
            if process.mem_usage > high_mem_threshold {
                let now = Utc::now();
                self.last_anomaly = Some(now);
                println!("[{}] Anomaly detected: High memory usage by process {} ({} bytes)",
                    now.format("%Y-%m-%d %H:%M:%S"),
                    process.name,
                    process.mem_usage
                );
                return true;
            }
        }
        false
    }

    /// Checks if there's a recent anomaly in the buffer (within last 60 seconds).
    fn has_recent_anomaly(&self) -> bool {
        if let Some(anomaly_time) = self.last_anomaly {
            let now = Utc::now();
            let diff = now.signed_duration_since(anomaly_time).num_seconds();
            return diff < 60;
        }
        false
    }

    /// Writes the daemon state to a state file for status queries.
    fn write_state_file(&self, config_path: &str) {
        let state_path = "/var/run/sys-snapd.state";
        
        let state = DaemonState {
            pid: std::process::id(),
            uptime_seconds: self.uptime_seconds,
            buffer_capacity: self.capacity,
            buffer_used: self.buffer.len(),
            last_anomaly: self.last_anomaly,
            capture_mode: match self.mode {
                CaptureMode::Lite => "lite".to_string(),
                CaptureMode::Standard => "standard".to_string(),
                CaptureMode::Advanced => "advanced".to_string(),
            },
            config_path: config_path.to_string(),
        };

        let state_json = serde_json::to_string_pretty(&state).unwrap_or_default();
        
        #[cfg(target_os = "linux")]
        {
            let _ = std::fs::write(state_path, state_json);
        }
        
        #[cfg(not(target_os = "linux"))]
        {
            if self.config.log_daemon_state {
                println!("[{}] State: {}", Utc::now().format("%Y-%m-%d %H:%M:%S"), state_json);
            }
        }
    }

    /// Serializes the entire buffer of `SystemState` snapshots to a JSON array
    /// and writes it to a uniquely named file (`crash_dump_[timestamp].json[.gz]`).
    ///
    /// Handles size limits, truncation, and compression based on configuration.
    ///
    /// # Errors
    ///
    /// Returns `AppError` if file creation, JSON serialization, or file writing fails.
    fn flush_to_disk(&self) -> Result<(), AppError> {
        use std::fs::File;
        use std::io::Write;

        let removed_count = self.truncate_buffer_if_needed();
        
        let buffer_size = self.calculate_buffer_size();
        let needs_compression = match self.config.compression {
            CompressionMode::Always => true,
            CompressionMode::Never => false,
            CompressionMode::Auto => buffer_size > (self.config.max_crash_dump_size / 2),
        };

        let timestamp = Utc::now().format("%Y%m%d%H%M%S").to_string();
        let (filename, file_data) = if needs_compression {
            let json_data = serde_json::to_string_pretty(&self.buffer).map_err(AppError::Json)?;
            
            use flate2::write::GzEncoder;
            let mut encoder = GzEncoder::new(json_data.as_bytes(), flate2::Compression::new(self.config.compression_level));
            let mut compressed_data = Vec::new();
            encoder.read_all(json_data.as_bytes(), &mut compressed_data).map_err(|e| {
                AppError::FileCreate(format!("Compression failed: {}", e)))
            })?;
            
            (format!("crash_dump_{}.json.gz", timestamp), compressed_data)
        } else {
            let json_data = serde_json::to_string_pretty(&self.buffer).map_err(AppError::Json)?;
            (format!("crash_dump_{}.json", timestamp), json_data.into_bytes())
        };

        let mut file = File::create(&filename).map_err(|e| AppError::FileCreate(e.to_string()))?;
        
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::Permissions::from_mode(0o600);
            file.set_permissions(perms).map_err(|e| AppError::FileCreate(e.to_string()))?;
        }

        file.write_all(&file_data).map_err(|e| AppError::FileWrite(e.to_string()))?;

        let compression_note = if needs_compression { " (compressed)" } else { "" };
        let truncation_note = if removed_count > 0 {
            format!(" (removed {} snapshots due to size limit)", removed_count)
        } else {
            String::new()
        };

        println!("[{}] Flushed {} snapshots to {}{}{}",
            chrono::Utc::now().format("%Y-%m-%d %H:%M:%S"),
            self.buffer.len(),
            filename,
            compression_note,
            truncation_note
        );
        
        Ok(())
    }
}

/// Command Line Interface (CLI) structure for `sys-snapd`.
#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Cli {
    /// Path to configuration file (default: /etc/sys-snapd.toml or local sys-snapd.toml).
    #[arg(short, long, value_name = "FILE")]
    config: Option<String>,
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
        /// Use lite mode (basic stats only).
        #[arg(long)]
        lite: bool,
        /// Use standard mode (basic + all processes).
        #[arg(long)]
        standard: bool,
        /// Use advanced mode (standard + system logs).
        #[arg(long)]
        advanced: bool,
    },
    /// Run as a background daemon, capturing snapshots and detecting anomalies.
    Daemon {
        /// Use lite mode (basic stats only).
        #[arg(long)]
        lite: bool,
        /// Use standard mode (basic + all processes).
        #[arg(long)]
        standard: bool,
        /// Use advanced mode (standard + system logs).
        #[arg(long)]
        advanced: bool,
    },
    /// Show daemon status (running state, buffer usage, uptime).
    Status,
}

/// Resolves the capture mode based on CLI flags and configuration.
///
/// CLI flags take precedence over the configuration file setting.
fn resolve_mode(config_mode: &CaptureMode, lite: bool, standard: bool, advanced: bool) -> CaptureMode {
    if lite {
        return CaptureMode::Lite;
    }
    if advanced {
        return CaptureMode::Advanced;
    }
    if standard {
        return CaptureMode::Standard;
    }
    config_mode.clone()
}

/// Main entry point of the `sys-snapd` application.
///
/// Parses CLI arguments, loads configuration, and executes either the
/// snapshot command, starts the daemon (flight recorder), or shows status.
///
/// # Errors
///
/// Returns `AppError` if any underlying operation fails.
#[tokio::main]
async fn main() -> Result<(), AppError> {
    let cli = Cli::parse();
    let config_path = cli.config.as_ref().map(|s| s.as_str());
    let config = load_config(config_path)?;

    match &cli.command {
        Commands::Status => {
            if let Some(state) = read_daemon_state() {
                let buffer_percent = if state.buffer_capacity > 0 {
                    (state.buffer_used as f64 / state.buffer_capacity as f64) * 100.0
                } else {
                    0.0
                };
                
                println!("Daemon Status:");
                println!("  PID: {}", state.pid);
                println!("  Uptime: {}s", state.uptime_seconds);
                println!("  Buffer: {}/{} snapshots ({:.1}%)",
                    state.buffer_used,
                    state.buffer_capacity,
                    buffer_percent
                );
                println!("  Mode: {}", state.capture_mode);
                println!("  Config: {}", state.config_path);
                
                if let Some(anomaly) = state.last_anomaly {
                    println!("  Last Anomaly: {}", anomaly.format("%Y-%m-%d %H:%M:%S UTC"));
                } else {
                    println!("  Last Anomaly: None");
                }
            } else {
                println!("Daemon not running");
                println!("  (No state file found at /var/run/sys-snapd.state)");
            }
        }
        Commands::Snapshot { output, lite, standard, advanced } => {
            use std::fs::OpenOptions;
            use std::io::Write;

            let capacity = 100;
            let mode = resolve_mode(&config.mode, *lite, *standard, *advanced);
            let mut recorder = FlightRecorder::new(capacity, config.clone(), mode);

            let snap = recorder.capture_snapshot();
            let json = serde_json::to_string_pretty(&snap)?;

            if let Some(path) = output {
                validate_path(path)?;
                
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
        Commands::Daemon { lite, standard, advanced } => {
            println!("Running in daemon mode...");
            let capacity = config.buffer_seconds * 1000 / (config.rate_ms as usize);
            let mode = resolve_mode(&config.mode, *lite, *standard, *advanced);
            let mut recorder = FlightRecorder::new(capacity, config.clone(), mode);

            let interval = tokio::time::Duration::from_millis(config.rate_ms);

            let state_file_path = config_path.unwrap_or_else(|| {
                if std::path::Path::new("/etc/sys-snapd.toml").exists() {
                    "/etc/sys-snapd.toml".to_string()
                } else {
                    "sys-snapd.toml".to_string()
                }
            });

            loop {
                recorder.tick();
                recorder.write_state_file(&state_file_path);
                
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
