use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::time::Duration;
use tempfile::TempDir;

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
    let tmp_dir = TempDir::new()?;
    let output_file = tmp_dir.path().join("test_snapshot_output.json");
    let output_str = output_file.to_string_lossy().to_string();

    let mut cmd = Command::cargo_bin("sys-snapd")?;
    cmd.arg("snapshot")
        .arg("--output")
        .arg(&output_str)
        .assert()
        .success()
        .stdout(predicate::str::contains(format!("Snapshot written to {}", output_str)));

    // Verify file content
    assert!(output_file.exists());
    let content = fs::read_to_string(&output_file)?;
    assert!(content.contains(r#""timestamp":"#));
    assert!(content.contains(r#""load_avg":"#));
    assert!(content.contains(r#""memory":"#));
    assert!(content.contains(r#""io_stats":"#));
    assert!(content.contains(r#""top_processes":"#));

    // tmp_dir is cleaned up automatically on drop
    Ok(())
}

// Integration test for daemon mode with anomaly detection and flushing.
// Uses a temp directory for both config and crash dump output.
#[tokio::test]
async fn test_daemon_anomaly_detection_flush() -> Result<(), Box<dyn std::error::Error>> {
    let tmp_dir = TempDir::new()?;
    let dump_dir = tmp_dir.path().to_string_lossy().to_string();

    // Create a temporary config file with low thresholds, short interval,
    // and crash_dump_dir pointing to our temp directory.
    let config_content = format!(
        r#"
        buffer_seconds = 10
        rate_ms = 100
        crash_dump_dir = "{}"
        [thresholds]
        cpu_percent = 0.1
        mem_bytes = 1000
    "#,
        dump_dir.replace('\\', "\\\\")
    );
    let config_path = tmp_dir.path().join("test_sys-snapd.toml");
    fs::write(&config_path, config_content)?;

    // Run the daemon in a separate process
    let mut cmd = Command::cargo_bin("sys-snapd")?;
    let child = cmd
        .arg("--config")
        .arg(config_path.to_string_lossy().as_ref())
        .arg("daemon")
        .spawn()?;

    // Wait for a short period to allow the daemon to run and potentially create a dump file
    tokio::time::sleep(Duration::from_secs(2)).await;

    // Terminate the daemon process
    child.kill()?;

    // Check for crash dump file in the temp directory
    let dump_files: Vec<_> = fs::read_dir(tmp_dir.path())?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("crash_dump_"))
        .collect();

    assert!(!dump_files.is_empty(), "No crash dump file found");

    // tmp_dir is cleaned up automatically on drop
    Ok(())
}
