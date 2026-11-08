//! What the server's computer is doing (SRV-293): processor use for the whole machine, for this server,
//! and for the programs it started (FFmpeg and ffprobe), and graphics use where the platform says.
//!
//! **Processor.** Read with `sysinfo`, which works on Linux, macOS, Windows and FreeBSD. A process's use
//! is a share of time since the previous reading, so the first reading waits
//! [`sysinfo::MINIMUM_CPU_UPDATE_INTERVAL`] (200 ms) between two looks, and later ones measure since the
//! last. Every figure here is a share of the whole machine, 0 to 100, so a server using two of four
//! cores fully is 50. The programs counted as FFmpeg's are every child process of this server, which
//! is all it starts.
//!
//! **Graphics.** There's no portable way, so each platform says what it can, and a device whose use
//! can't be read is listed with no `busy_percent` rather than a guess:
//!
//! - macOS: every graphics device, with its use (IOKit's "Device Utilization %", through `sysinfo`).
//! - Windows: every adapter, with its use (performance counters, through `sysinfo`). The use is a
//!   difference between two looks, and the reader can't be kept between requests, so each reading
//!   takes two, 200 ms apart.
//! - Linux: every graphics card in `/sys/class/drm`. Only AMD's driver gives its use there
//!   (`gpu_busy_percent`). Intel's, which an N100 has, doesn't: reading it needs perf counters and
//!   root. NVIDIA's needs its own library (NVML), which isn't loaded here. Both are listed with no use.
//! - Anywhere else: no devices.
//!
//! Readings are kept for [`FRESH_FOR`], so several admins' screens asking every 2 s cost one reading.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

/// How long one reading answers every request (working number). Half the Overview's 2 s.
pub const FRESH_FOR: Duration = Duration::from_secs(1);

/// One graphics device.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GpuReading {
    /// Who made it, when known: `Intel`, `AMD`, `NVIDIA`, `Apple`, or as the platform names it.
    pub vendor: Option<String>,
    /// Its model, when the platform names it.
    pub model: Option<String>,
    /// How busy it is, 0 to 100. `None` when this platform can't say.
    pub busy_percent: Option<f32>,
}

/// One reading of the machine.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Reading {
    /// Logical processors.
    pub cpu_cores: usize,
    /// The whole machine's processor use, 0 to 100.
    pub machine_cpu_percent: Option<f32>,
    /// This server's own, as a share of the whole machine.
    pub server_cpu_percent: Option<f32>,
    /// Every program this server started, together, as a share of the whole machine.
    pub ffmpeg_cpu_percent: Option<f32>,
    /// How many programs this server has running now.
    pub ffmpeg_processes: u32,
    /// Graphics devices.
    pub gpus: Vec<GpuReading>,
    /// When this was read, in milliseconds since 1970.
    pub read_at_ms: i64,
}

/// Reads the machine, at most once every [`FRESH_FOR`]. Clones share it.
#[derive(Clone, Default)]
pub struct Resources {
    sampler: Arc<Mutex<Sampler>>,
}

#[derive(Default)]
struct Sampler {
    system: Option<System>,
    #[cfg(target_os = "macos")]
    gpus: Option<sysinfo::Gpus>,
    last: Option<(Instant, Reading)>,
}

impl Resources {
    /// A reading no older than [`FRESH_FOR`]. The first takes about 200 ms. The work is done off the
    /// async workers, because it's many small system calls.
    pub(crate) async fn read(&self) -> Option<Reading> {
        let sampler = self.sampler.clone();
        tokio::task::spawn_blocking(move || {
            sampler.lock().unwrap_or_else(|e| e.into_inner()).sample()
        })
        .await
        .ok()
    }
}

impl Sampler {
    fn sample(&mut self) -> Reading {
        if let Some((at, reading)) = &self.last
            && at.elapsed() < FRESH_FOR
        {
            return reading.clone();
        }
        let first = self.system.is_none();
        if first {
            self.system = System::new().ok();
        }
        let reading = match self.system.as_mut() {
            Some(system) => {
                look(system);
                if first {
                    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
                    look(system);
                }
                cpu_reading(system)
            }
            None => Reading {
                cpu_cores: 0,
                machine_cpu_percent: None,
                server_cpu_percent: None,
                ffmpeg_cpu_percent: None,
                ffmpeg_processes: 0,
                gpus: Vec::new(),
                read_at_ms: 0,
            },
        };
        let reading = Reading {
            gpus: self.gpus(),
            read_at_ms: mp_db::now_ms(),
            ..reading
        };
        self.last = Some((Instant::now(), reading.clone()));
        reading
    }

    #[cfg(target_os = "macos")]
    fn gpus(&mut self) -> Vec<GpuReading> {
        match self.gpus.as_mut() {
            Some(gpus) => gpus.refresh(true),
            None => self.gpus = sysinfo::Gpus::new_with_refreshed_list().ok(),
        }
        self.gpus.as_ref().map(gpu_readings).unwrap_or_default()
    }

    /// Windows' reader holds handles that can't move between threads, so it can't be kept in the
    /// shared sampler. Its use is a difference between two looks, so each reading takes two, 200 ms
    /// apart, on the blocking thread that asked.
    #[cfg(windows)]
    fn gpus(&mut self) -> Vec<GpuReading> {
        let Ok(mut gpus) = sysinfo::Gpus::new_with_refreshed_list() else {
            return Vec::new();
        };
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        gpus.refresh(true);
        gpu_readings(&gpus)
    }

    #[cfg(target_os = "linux")]
    fn gpus(&mut self) -> Vec<GpuReading> {
        linux_gpus(std::path::Path::new("/sys/class/drm"))
    }

    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    fn gpus(&mut self) -> Vec<GpuReading> {
        Vec::new()
    }
}

#[cfg(any(target_os = "macos", windows))]
fn gpu_readings(gpus: &sysinfo::Gpus) -> Vec<GpuReading> {
    gpus.iter()
        .map(|gpu| GpuReading {
            vendor: gpu.vendor().map(str::to_owned),
            model: gpu.model().map(str::to_owned),
            busy_percent: gpu.usage().filter(|u| u.is_finite()),
        })
        .collect()
}

/// Looks at the processors and every process again. Only processor time is read for each process.
fn look(system: &mut System) {
    system.refresh_cpu_usage();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cpu(),
    );
}

fn cpu_reading(system: &System) -> Reading {
    let cores = system.cpus().len();
    // A process's use is a share of one processor, so 200 is two of them.
    let share = |percent: f32| (cores > 0).then(|| (percent / cores as f32).clamp(0.0, 100.0));
    let me = sysinfo::get_current_pid().ok();
    let server = me
        .and_then(|me| system.process(me))
        .and_then(|p| share(p.cpu_usage()));
    let (children, count) = system
        .processes()
        .values()
        .filter(|p| me.is_some() && p.parent() == me)
        .fold((0.0_f32, 0_u32), |(sum, n), p| (sum + p.cpu_usage(), n + 1));
    Reading {
        cpu_cores: cores,
        machine_cpu_percent: (cores > 0).then(|| system.global_cpu_usage().clamp(0.0, 100.0)),
        server_cpu_percent: server,
        ffmpeg_cpu_percent: me.and_then(|_| share(children)),
        ffmpeg_processes: count,
        gpus: Vec::new(),
        read_at_ms: 0,
    }
}

/// Every graphics card under `drm` (`/sys/class/drm` on a real machine): `card0`, `card1` and so
/// on, not their outputs such as `card0-HDMI-A-1`. Only a class starting `0x03` is graphics.
#[cfg(any(target_os = "linux", test))]
fn linux_gpus(drm: &std::path::Path) -> Vec<GpuReading> {
    let read = |path: std::path::PathBuf| std::fs::read_to_string(path).ok();
    let Ok(entries) = std::fs::read_dir(drm) else {
        return Vec::new();
    };
    let mut cards: Vec<(String, std::path::PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.starts_with("card") && !name.contains('-')).then(|| (name, e.path()))
        })
        .collect();
    cards.sort();
    cards
        .into_iter()
        .filter_map(|(_, card)| {
            let device = card.join("device");
            let class = read(device.join("class"))?;
            if !class.trim().starts_with("0x03") {
                return None;
            }
            let vendor = read(device.join("vendor")).map(|id| {
                match id.trim() {
                    "0x8086" => "Intel",
                    "0x1002" => "AMD",
                    "0x10de" => "NVIDIA",
                    other => return other.to_owned(),
                }
                .to_owned()
            });
            let busy_percent = read(device.join("gpu_busy_percent"))
                .and_then(|text| text.trim().parse::<f32>().ok())
                .filter(|n| n.is_finite())
                .map(|n| n.clamp(0.0, 100.0));
            Some(GpuReading {
                vendor,
                model: None,
                busy_percent,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(drm: &std::path::Path, name: &str, files: &[(&str, &str)]) {
        let device = drm.join(name).join("device");
        std::fs::create_dir_all(&device).unwrap();
        for (file, text) in files {
            std::fs::write(device.join(file), text).unwrap();
        }
    }

    /// An AMD card says how busy it is, an Intel one doesn't and isn't guessed, and outputs and things
    /// that aren't graphics are left out.
    #[test]
    fn linux_cards_give_their_use_only_where_the_driver_says_it() {
        let drm = tempfile::tempdir().unwrap();
        card(
            drm.path(),
            "card0",
            &[("class", "0x030000\n"), ("vendor", "0x8086\n")],
        );
        card(
            drm.path(),
            "card1",
            &[
                ("class", "0x030000\n"),
                ("vendor", "0x1002\n"),
                ("gpu_busy_percent", "37\n"),
            ],
        );
        card(
            drm.path(),
            "card1-HDMI-A-1",
            &[("class", "0x030000\n"), ("vendor", "0x1002\n")],
        );
        card(
            drm.path(),
            "card2",
            &[("class", "0x0c0330\n"), ("vendor", "0x8086\n")],
        );
        card(drm.path(), "renderD128", &[("class", "0x030000\n")]);
        let found = linux_gpus(drm.path());
        assert_eq!(
            found,
            vec![
                GpuReading {
                    vendor: Some("Intel".into()),
                    model: None,
                    busy_percent: None,
                },
                GpuReading {
                    vendor: Some("AMD".into()),
                    model: None,
                    busy_percent: Some(37.0),
                },
            ]
        );
        assert!(linux_gpus(&drm.path().join("missing")).is_empty());
    }

    /// A busy child process is counted as this server's, and as a share of the whole machine.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_busy_child_is_counted_and_a_reading_is_kept_for_a_moment() {
        let mut busy = tokio::process::Command::new("/bin/sh")
            .args(["-c", "while :; do :; done"])
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let resources = Resources::default();
        let first = resources.read().await.unwrap();
        assert!(first.cpu_cores > 0, "{first:?}");
        assert!(first.ffmpeg_processes >= 1, "{first:?}");
        // The same reading, since it's fresh.
        assert_eq!(resources.read().await.unwrap(), first);
        tokio::time::sleep(FRESH_FOR + Duration::from_millis(300)).await;
        let later = resources.read().await.unwrap();
        assert!(later.read_at_ms > first.read_at_ms);
        let children = later.ffmpeg_cpu_percent.unwrap();
        let one_core = 100.0 / later.cpu_cores as f32;
        // A spinning shell keeps one processor busy, give or take what the machine is doing.
        assert!(
            children > one_core * 0.3 && children <= one_core * 1.5 + 1.0,
            "{later:?}"
        );
        for percent in [later.machine_cpu_percent, later.server_cpu_percent] {
            assert!(
                percent.is_some_and(|p| (0.0..=100.0).contains(&p)),
                "{later:?}"
            );
        }
        busy.kill().await.unwrap();
    }
}
