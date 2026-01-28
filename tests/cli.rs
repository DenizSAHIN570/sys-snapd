use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::time::Duration;

#[test]
fn test_snapshot_command_stdout() -> Result<(), Box<dyn std::error::Error>> {
    let mut cmd = Command::cargo_bin("sys-snapd")?;
    cmd.arg("snapshot").assert().success().stdout(
        predicate::str::contains(r#""timestamp":"#)
            .and(predicate::str::contains(r#""load_avg":"#))
            .and(predicate::str::contains(r#""memory":"#))
            .and(predicate::str::contains(r#""io_stats":"#))
            .and(predicate::str::contains(r#""top_processes":"#)),
    );
    Ok(())
}

#[test]
fn test_snapshot_command_output_file() -> Result<(), Box<dyn std::error::Error>> {
    let output_file = "test_snapshot_output.json";
    // Clean up previous test runs
    let _ = fs::remove_file(output_file);

    let mut cmd = Command::cargo_bin("sys-snapd")?;
    cmd.arg("snapshot")
        .arg("--output")
        .arg(output_file)
        .assert()
        .success()
        .stdout(predicate::str::contains(format!("Snapshot written to {}", output_file)));

    // Verify file content
    assert!(fs::metadata(output_file).is_ok());
    let content = fs::read_to_string(output_file)?;
    assert!(content.contains(r#""timestamp":"#));
    assert!(content.contains(r#""load_avg":"#));
    assert!(content.contains(r#""memory":"#));
    assert!(content.contains(r#""io_stats":"#));
    assert!(content.contains(r#""top_processes":"#));

    // Clean up
    let _ = fs::remove_file(output_file);
    Ok(())
}

// Integration test for daemon mode with anomaly detection and flushing
// This test is more complex as it requires running the daemon for a short period
// and then checking for the creation of a crash dump file.
#[tokio::test]
async fn test_daemon_anomaly_detection_flush() -> Result<(), Box<dyn std::error::Error>> {
    // Create a temporary config file with low thresholds and short interval
    let config_content = r#"
        buffer_seconds = 10
        rate_ms = 100
        [thresholds]
        cpu_percent = 0.1
        mem_bytes = 1000
    "#;
    fs::write("test_sys-snapd.toml", config_content)?;

    // Run the daemon in a separate process
    let mut cmd = Command::cargo_bin("sys-snapd")?;
    let child = cmd.arg("daemon").env("SYS_SNAPD_CONFIG", "test_sys-snapd.toml").spawn()?; // Pass config via env

    // Wait for a short period to allow the daemon to run and potentially create a dump file
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Terminate the daemon process
    child.kill()?;

    // Check for crash dump file
    let dump_file_pattern = "crash_dump_*.json";
    let dump_files: Vec<_> = fs::read_dir(".")?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("crash_dump_"))
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".json"))
        .collect();

    assert!(!dump_files.is_empty(), "No crash dump file found");

    // Clean up
    for file in dump_files {
        let _ = fs::remove_file(file.path());
    }
    let _ = fs::remove_file("test_sys-snapd.toml");
    Ok(())
}