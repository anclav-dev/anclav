//! Unit tests for laptop battery parsing and low-battery hysteresis (`power.rs`).

use std::fs;
use std::path::Path;

use super::{BatteryStatus, PowerMonitor, PowerTick, parse_linux_power_supply, parse_pmset_batt};

fn write_supply(root: &Path, name: &str, files: &[(&str, &str)]) {
    let dir = root.join(name);
    fs::create_dir_all(&dir).unwrap();
    for (file, contents) in files {
        fs::write(dir.join(file), contents).unwrap();
    }
}

#[test]
fn parse_pmset_batt_handles_battery_ac_and_desktops() {
    let battery = "\
Now drawing from 'Battery Power'
 -InternalBattery-0 (id=12345678)\t42%; discharging; 3:12 remaining present: true
";
    assert_eq!(
        parse_pmset_batt(battery),
        Some(BatteryStatus {
            on_battery: true,
            percent: Some(42),
        })
    );

    let ac_laptop = "\
Now drawing from 'AC Power'
 -InternalBattery-0 (id=12345678)\t98%; charging; 0:15 remaining present: true
";
    assert_eq!(
        parse_pmset_batt(ac_laptop),
        Some(BatteryStatus {
            on_battery: false,
            percent: Some(98),
        })
    );

    let desktop = "Now drawing from 'AC Power'\n";
    assert_eq!(parse_pmset_batt(desktop), None);
    assert_eq!(parse_pmset_batt(""), None);
    assert_eq!(parse_pmset_batt("unexpected output"), None);
}

#[test]
fn parse_linux_power_supply_reads_system_batteries_and_ignores_desktop_or_peripherals() {
    let dir = tempfile::tempdir().unwrap();
    // Desktop with only AC Mains adapter.
    write_supply(dir.path(), "AC", &[("type", "Mains\n"), ("online", "1\n")]);
    // Wireless mouse peripheral battery must be ignored.
    write_supply(
        dir.path(),
        "hid-mouse",
        &[
            ("type", "Battery\n"),
            ("scope", "Device\n"),
            ("status", "Discharging\n"),
            ("capacity", "5\n"),
        ],
    );
    assert_eq!(parse_linux_power_supply(dir.path()), None);

    // System laptop battery discharging at 18%.
    write_supply(
        dir.path(),
        "BAT0",
        &[
            ("type", "Battery\n"),
            ("present", "1\n"),
            ("status", "Discharging\n"),
            ("capacity", "18\n"),
        ],
    );
    assert_eq!(
        parse_linux_power_supply(dir.path()),
        Some(BatteryStatus {
            on_battery: true,
            percent: Some(18),
        })
    );

    // Plugged in and charging.
    write_supply(
        dir.path(),
        "BAT0",
        &[
            ("type", "Battery\n"),
            ("present", "1\n"),
            ("status", "Charging\n"),
            ("capacity", "64\n"),
        ],
    );
    assert_eq!(
        parse_linux_power_supply(dir.path()),
        Some(BatteryStatus {
            on_battery: false,
            percent: Some(64),
        })
    );
}

#[test]
fn low_battery_hysteresis_triggers_once_and_resets_only_on_ac_or_five_percent_recovery() {
    let monitor = PowerMonitor::default();
    let batt = |on_battery, percent| {
        Some(BatteryStatus {
            on_battery,
            percent: Some(percent),
        })
    };

    // Unplug at 30%: transitions to battery, does not trigger 20% threshold.
    assert_eq!(
        monitor.apply_reading(batt(true, 30), 20),
        PowerTick {
            on_battery_changed: Some(true),
            trigger_low_battery: None,
        }
    );
    assert!(monitor.on_battery());

    // Drop to 20%: triggers once.
    assert_eq!(
        monitor.apply_reading(batt(true, 20), 20),
        PowerTick {
            on_battery_changed: None,
            trigger_low_battery: Some(20),
        }
    );

    // Drop further to 18% or bounce to 24% (< 20 + 5): stays tripped, no repeat trigger.
    assert_eq!(
        monitor.apply_reading(batt(true, 18), 20).trigger_low_battery,
        None
    );
    assert_eq!(
        monitor.apply_reading(batt(true, 24), 20).trigger_low_battery,
        None
    );
    assert_eq!(
        monitor.apply_reading(batt(true, 19), 20).trigger_low_battery,
        None
    );

    // Recover to 25% (>= 20 + 5): clears hysteresis latch; next drop to 20% triggers again.
    assert_eq!(
        monitor.apply_reading(batt(true, 25), 20).trigger_low_battery,
        None
    );
    assert_eq!(
        monitor.apply_reading(batt(true, 20), 20).trigger_low_battery,
        Some(20)
    );

    // Plugging into AC resets both `on_battery` and the hysteresis latch.
    assert_eq!(
        monitor.apply_reading(batt(false, 20), 20),
        PowerTick {
            on_battery_changed: Some(false),
            trigger_low_battery: None,
        }
    );
    assert!(!monitor.on_battery());

    // Unplugging again at 15% triggers immediately.
    assert_eq!(
        monitor.apply_reading(batt(true, 15), 20),
        PowerTick {
            on_battery_changed: Some(true),
            trigger_low_battery: Some(15),
        }
    );

    // Disabled threshold (0) never triggers.
    assert_eq!(monitor.apply_reading(batt(true, 5), 0).trigger_low_battery, None);
}

#[test]
fn wake_interrupts_poll_wait_promptly() {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    let monitor = Arc::new(PowerMonitor::default());
    let bg = Arc::clone(&monitor);
    let started = Instant::now();
    let handle = std::thread::spawn(move || {
        bg.wait_poll(Duration::from_secs(10));
    });
    std::thread::sleep(Duration::from_millis(20));
    monitor.wake();
    handle.join().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "wake() did not interrupt wait_poll promptly: {:?}",
        started.elapsed()
    );
}
