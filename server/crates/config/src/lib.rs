//! Server settings from four layers, lowest to highest: built-in defaults, the config file, the
//! admin API, and environment variables (SRV-013).
//!
//! Plan 01 puts config in the `server-bin` crate. It lives here instead because the API crate
//! also needs it, and nothing can depend on a binary crate.
//!
//! Every setting is listed once in [`SETTINGS`]. Unknown names, wrong types and bad values all
//! give a plain-language error that names the setting.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde_json::Value;

/// Prefix of the environment variables that set config, as in `MP_SERVER_SCAN__PROBE_WORKERS`.
pub const ENV_PREFIX: &str = "MP_SERVER_";

/// The environment variable that names the config file. It isn't itself a setting.
pub const ENV_CONFIG_FILE: &str = "MP_SERVER_CONFIG";

#[derive(Debug, Clone, Copy)]
enum Kind {
    Text {
        max_len: usize,
    },
    Int {
        min: i64,
        max: i64,
    },
    Directory,
    /// A folder that may be empty (meaning a default) and may not exist yet.
    OptionalFolder,
    OptionalExecutable,
    LoopbackAddress,
    PublicUrl,
    DatabaseUrl,
    LogLevel,
    ProxyList,
    /// Full folder paths, separated as the system separates `PATH`: `:` on Linux and macOS, `;`
    /// on Windows. May be empty.
    FolderList,
    Flag,
    /// An IANA time zone name such as `Europe/London`, or empty for the computer's own zone.
    TimeZone,
}

/// The description of one setting.
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    /// The dotted name, such as `scan.probe_workers`.
    pub key: &'static str,
    kind: Kind,
    default: DefaultValue,
    /// Whether the admin API may change this setting while the server runs.
    pub is_editable: bool,
    /// Whether the value is hidden from errors and the admin API.
    pub is_secret: bool,
}

#[derive(Debug, Clone, Copy)]
enum DefaultValue {
    Text(&'static str),
    Int(i64),
    Flag(bool),
}

/// Every setting the server knows. Not editable through the API, on purpose:
/// `scan.ffprobe_path` (the server runs that file, so an API write would be code execution);
/// `database.url` and `server.data_dir` (needed before the database opens);
/// `server.bind`, `jobs.workers`, `playback.segment_cache_max_mb`, `scan.watch` and
/// `scan.reconcile_interval_mins` and `web.root` (read once at startup);
/// `server.trusted_proxies` (it decides whose address a request is counted against, so it comes
/// only from the file or the environment, SRV-026); `limits.tracked_keys` (it sizes the rate
/// limiter's memory once, at startup); `server.public_url` (passkeys are tied to it, so changing it
/// strands every passkey, SRV-031).
pub const SETTINGS: &[Setting] = &[
    Setting {
        key: "server.name",
        kind: Kind::Text { max_len: 100 },
        default: DefaultValue::Text("Media server"),
        is_editable: true,
        is_secret: false,
    },
    // The time zone profile time windows are read in (SRV-037). Empty means the computer's own. The
    // server is in the home, so its zone is the household's; a device's own zone is never asked.
    Setting {
        key: "server.time_zone",
        kind: Kind::TimeZone,
        default: DefaultValue::Text(""),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "server.bind",
        kind: Kind::LoopbackAddress,
        default: DefaultValue::Text("127.0.0.1:8096"),
        is_editable: false,
        is_secret: false,
    },
    Setting {
        key: "server.data_dir",
        kind: Kind::Directory,
        default: DefaultValue::Text("server-data"),
        is_editable: false,
        is_secret: false,
    },
    Setting {
        key: "database.url",
        kind: Kind::DatabaseUrl,
        default: DefaultValue::Text(""),
        is_editable: false,
        is_secret: true,
    },
    Setting {
        key: "database.max_connections",
        kind: Kind::Int { min: 1, max: 64 },
        default: DefaultValue::Int(8),
        is_editable: false,
        is_secret: false,
    },
    Setting {
        key: "logging.level",
        kind: Kind::LogLevel,
        default: DefaultValue::Text("info"),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "jobs.workers",
        kind: Kind::Int { min: 1, max: 64 },
        default: DefaultValue::Int(2),
        is_editable: false,
        is_secret: false,
    },
    Setting {
        key: "scan.ffprobe_path",
        kind: Kind::OptionalExecutable,
        default: DefaultValue::Text(""),
        is_editable: false,
        is_secret: false,
    },
    Setting {
        key: "scan.probe_workers",
        kind: Kind::Int { min: 1, max: 64 },
        default: DefaultValue::Int(4),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "scan.walk_queue_capacity",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(256),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "scan.probe_timeout_secs",
        kind: Kind::Int { min: 1, max: 3600 },
        default: DefaultValue::Int(30),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "server.trusted_proxies",
        kind: Kind::ProxyList,
        default: DefaultValue::Text(""),
        is_editable: false,
        is_secret: false,
    },
    // The address people open the server at, such as `https://media.example.com` (SRV-031). Passkeys
    // are tied to its host name, so they work only when it's HTTPS on a name, or `http://localhost`.
    // Empty means unknown, and then passkeys are off.
    Setting {
        key: "server.public_url",
        kind: Kind::PublicUrl,
        default: DefaultValue::Text(""),
        is_editable: false,
        is_secret: false,
    },
    Setting {
        key: "limits.window_secs",
        kind: Kind::Int { min: 1, max: 3600 },
        default: DefaultValue::Int(60),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.api_per_device",
        kind: Kind::Int {
            min: 1,
            max: 1_000_000,
        },
        default: DefaultValue::Int(600),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.anonymous_per_address",
        kind: Kind::Int {
            min: 1,
            max: 1_000_000,
        },
        default: DefaultValue::Int(120),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.sign_in_per_address",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(30),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.sign_in_per_account",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(60),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.device_codes_per_address",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(60),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.device_codes_per_account",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(30),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.password_per_address",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(30),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.password_per_account",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(10),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.event_tickets_per_address",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(120),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.event_tickets_per_account",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(60),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.pairing_requests_per_address",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(10),
        is_editable: true,
        is_secret: false,
    },
    // Passkey sign-ins and registrations (SRV-031): each attempt is two requests, begin and finish.
    Setting {
        key: "limits.passkeys_per_address",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(60),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.passkeys_per_account",
        kind: Kind::Int {
            min: 1,
            max: 100_000,
        },
        default: DefaultValue::Int(30),
        is_editable: true,
        is_secret: false,
    },
    Setting {
        key: "limits.tracked_keys",
        kind: Kind::Int {
            min: 100,
            max: 1_000_000,
        },
        default: DefaultValue::Int(10_000),
        is_editable: false,
        is_secret: false,
    },
    // Watch library folders on local disks for changes (SRV-042). Folders on a network share are
    // never watched, as their events can't be trusted; reconcile finds their changes.
    Setting {
        key: "scan.watch",
        kind: Kind::Flag,
        default: DefaultValue::Flag(true),
        is_editable: false,
        is_secret: false,
    },
    // How often every library is walked in full, to find what watching missed, and every change on
    // a network share (SRV-042). A day at most.
    Setting {
        key: "scan.reconcile_interval_mins",
        kind: Kind::Int { min: 1, max: 1440 },
        default: DefaultValue::Int(15),
        is_editable: false,
        is_secret: false,
    },
    // Off until an owner turns it on: no ticket says it starts on, and the name may be personal.
    // It also needs a non-loopback `server.bind`, which this version refuses (SRV-024).
    Setting {
        key: "discovery.advertise",
        kind: Kind::Flag,
        default: DefaultValue::Flag(false),
        is_editable: true,
        is_secret: false,
    },
    // The most disk every playback session's segments may take together, in MiB (SRV-078). 16 GiB
    // unless set. The least is 256 MiB, room for a few films' segments ahead of their players.
    Setting {
        key: "playback.segment_cache_max_mb",
        kind: Kind::Int {
            min: 256,
            max: 16 * 1024 * 1024,
        },
        default: DefaultValue::Int(16 * 1024),
        is_editable: false,
        is_secret: false,
    },
    // The folder holding the browser app's build (SRV-228), read once at start. Empty means the
    // `web` folder beside the server program. Not editable through the API: it decides what code
    // every browser that opens the server runs.
    Setting {
        key: "web.root",
        kind: Kind::OptionalFolder,
        default: DefaultValue::Text(""),
        is_editable: false,
        is_secret: false,
    },
    // The folders the admin folder browser may show, and everything inside them (threat model,
    // section 8, path traversal). Empty means the system's usual places for media. Not editable
    // through the API: a stolen admin token mustn't be able to widen what it can list.
    Setting {
        key: "library.browse_roots",
        kind: Kind::FolderList,
        default: DefaultValue::Text(""),
        is_editable: false,
        is_secret: false,
    },
];

/// Where a setting's value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The built-in default.
    Default,
    /// The config file.
    File,
    /// The admin API.
    Admin,
    /// An environment variable.
    Environment,
}

/// One thing wrong with the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigIssue {
    /// The setting at fault.
    pub setting: String,
    /// A plain-language explanation, including what to do.
    pub message: String,
    /// A stable code for API clients.
    pub code: &'static str,
}

/// All problems found while loading settings.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub struct ConfigError {
    /// Every problem, so people can fix them in one go.
    pub issues: Vec<ConfigIssue>,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let lines: Vec<&str> = self.issues.iter().map(|i| i.message.as_str()).collect();
        f.write_str(&lines.join("\n"))
    }
}

/// The checked settings.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Config {
    pub server_name: String,
    pub bind: SocketAddr,
    pub data_dir: PathBuf,
    pub database_url: String,
    pub database_max_connections: u32,
    pub log_level: String,
    pub job_workers: usize,
    pub ffprobe_path: Option<PathBuf>,
    pub probe_workers: usize,
    pub walk_queue_capacity: usize,
    pub probe_timeout_secs: u64,
    /// The reverse proxies whose `X-Forwarded-For` is believed. Empty means none (SRV-026).
    pub trusted_proxies: Vec<ProxyRange>,
    /// The address people open the server at, as `scheme://host[:port]` in lower case, with no
    /// default port and no slash at the end. `None` when it isn't set (SRV-031).
    pub public_url: Option<String>,
    /// Request rate limits (SRV-026).
    pub limits: Limits,
    /// Whether the server announces itself on the local network with mDNS (SRV-024).
    pub discovery_advertise: bool,
    pub segment_cache_max_mb: u64,
    /// Whether library folders on local disks are watched for changes (SRV-042).
    pub watch_folders: bool,
    /// Minutes between full walks of every library (SRV-042).
    pub reconcile_interval_mins: u64,
    /// `web.root`: where the browser app's build is. `None` means the `web` folder beside the program.
    pub web_root: Option<PathBuf>,
    /// `library.browse_roots`: the folders the admin folder browser may show. Empty means the
    /// system's usual places for media, worked out where it's used.
    pub browse_roots: Vec<PathBuf>,
    /// `server.time_zone`: an IANA name, already checked, or empty for the computer's own zone.
    pub time_zone: String,
}

/// How many requests each kind of caller may make in one window (SRV-026). Each limit counts on its
/// own, and a request over any limit it falls under is refused with `429` until its window ends.
/// "Per address" means one IPv4 address, or one IPv6 /64 (SRV-262).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Limits {
    /// The length of every window, in seconds.
    pub window_secs: u64,
    /// Requests from one signed-in device, other than media reads, which are never counted.
    pub api_per_device: u32,
    /// Requests with no token from one address, other than media reads.
    pub anonymous_per_address: u32,
    pub sign_in_per_address: u32,
    pub sign_in_per_account: u32,
    pub device_codes_per_address: u32,
    pub device_codes_per_account: u32,
    pub password_per_address: u32,
    pub password_per_account: u32,
    pub event_tickets_per_address: u32,
    pub event_tickets_per_account: u32,
    /// Requests to pair from the local network (SRV-039), on top of `device_codes_per_address`.
    pub pairing_requests_per_address: u32,
    /// Passkey sign-in and registration requests, begin and finish alike (SRV-031).
    pub passkeys_per_address: u32,
    /// Passkey registrations per account, and passkey sign-ins that name a username (SRV-031).
    pub passkeys_per_account: u32,
    /// The most callers the limiter remembers at once, which caps its memory.
    pub tracked_keys: usize,
}

/// One trusted proxy address, or a range of them written as `address/prefix`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProxyRange {
    network: IpAddr,
    prefix: u8,
}

impl ProxyRange {
    /// Reads `192.0.2.7`, `10.0.0.0/8`, `::1` or `fd00::/8`.
    pub fn parse(text: &str) -> Option<Self> {
        let (address, prefix) = match text.split_once('/') {
            Some((address, prefix)) => (address, Some(prefix)),
            None => (text, None),
        };
        let network: IpAddr = address.trim().parse().ok()?;
        let most = if network.is_ipv4() { 32 } else { 128 };
        let prefix = match prefix {
            Some(p) => p.trim().parse::<u8>().ok().filter(|p| *p <= most)?,
            None => most,
        };
        Some(Self { network, prefix })
    }

    /// Whether this address is in the range. An IPv4 address mapped into IPv6 counts as IPv4.
    pub fn contains(&self, address: IpAddr) -> bool {
        let address = match address {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(address, IpAddr::V4),
            v4 => v4,
        };
        match (self.network, address) {
            (IpAddr::V4(net), IpAddr::V4(ip)) => {
                let mask = u32::MAX
                    .checked_shl(32 - u32::from(self.prefix))
                    .unwrap_or(0);
                u32::from(net) & mask == u32::from(ip) & mask
            }
            (IpAddr::V6(net), IpAddr::V6(ip)) => {
                let mask = u128::MAX
                    .checked_shl(128 - u32::from(self.prefix))
                    .unwrap_or(0);
                u128::from(net) & mask == u128::from(ip) & mask
            }
            _ => false,
        }
    }
}

fn folder_list(text: &str) -> Vec<PathBuf> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    std::env::split_paths(text)
        .filter(|p| !p.as_os_str().is_empty())
        .collect()
}

/// Reads `scheme://host[:port]` with an optional `/` at the end, and writes it back in lower case,
/// leaving out the scheme's default port and the slash. `None` for anything else: another scheme, a
/// path, a query, a user name, or a host or port that can't be read.
fn public_url(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let (scheme, rest) = lower.split_once("://")?;
    let default_port = match scheme {
        "https" => 443,
        "http" => 80,
        _ => return None,
    };
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if authority.is_empty() || authority.contains(['/', '?', '#', '@', '\\']) {
        return None;
    }
    // A bracketed IPv6 address, or a name or IPv4 address, then an optional port.
    let (host, port) = if let Some(inner) = authority.strip_prefix('[') {
        let (address, after) = inner.split_once(']')?;
        address.parse::<std::net::Ipv6Addr>().ok()?;
        let port = match after {
            "" => None,
            other => Some(other.strip_prefix(':')?),
        };
        (format!("[{address}]"), port)
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host.to_string(), Some(port)),
            None => (authority.to_string(), None),
        }
    };
    let host_ok = host.starts_with('[')
        || (!host.is_empty()
            && host.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            }));
    if !host_ok {
        return None;
    }
    let port = match port {
        Some(p) => Some(p.parse::<u16>().ok().filter(|p| *p != 0)?),
        None => None,
    };
    Some(match port {
        Some(p) if p != default_port => format!("{scheme}://{host}:{p}"),
        _ => format!("{scheme}://{host}"),
    })
}

fn proxy_list(text: &str) -> Vec<ProxyRange> {
    text.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .filter_map(ProxyRange::parse)
        .collect()
}

/// One row of the settings view for the admin API.
#[derive(Debug, Clone)]
#[allow(missing_docs)]
pub struct SettingView {
    pub key: &'static str,
    pub value: Value,
    pub source: Source,
    pub is_editable: bool,
    pub is_secret: bool,
}

/// The raw input layers. Keeping them lets an admin change re-run the same checks.
#[derive(Debug, Clone, Default)]
pub struct Layers {
    file: BTreeMap<String, Value>,
    admin: BTreeMap<String, Value>,
    env: BTreeMap<String, Value>,
}

impl Layers {
    /// Reads a TOML config file. Unknown settings are errors, so a typo can't silently do nothing.
    pub fn with_file_text(mut self, text: &str) -> Result<Self, ConfigError> {
        let table: toml::Table = toml::from_str(text).map_err(|e| {
            one_issue(
                "config file",
                "CONFIG.FILE_UNREADABLE",
                format!(
                    "The config file isn't valid TOML. {} Fix the file, or remove it to use the defaults.",
                    e.message()
                ),
            )
        })?;
        let mut flat = BTreeMap::new();
        let mut issues = Vec::new();
        flatten("", &toml::Value::Table(table), &mut flat, &mut issues);
        check_known(flat.keys(), "in the config file", &mut issues);
        if !issues.is_empty() {
            return Err(ConfigError { issues });
        }
        self.file = flat;
        Ok(self)
    }

    /// Reads settings from variables named `MP_SERVER_<SECTION>__<NAME>`.
    pub fn with_env(
        mut self,
        vars: impl IntoIterator<Item = (String, String)>,
    ) -> Result<Self, ConfigError> {
        let mut issues = Vec::new();
        let mut env = BTreeMap::new();
        for (name, value) in vars {
            let Some(rest) = name.strip_prefix(ENV_PREFIX) else {
                continue;
            };
            if name == ENV_CONFIG_FILE {
                continue;
            }
            let key = rest.to_lowercase().replace("__", ".");
            check_known(
                [&key],
                &format!("from the environment variable {name}"),
                &mut issues,
            );
            env.insert(key, Value::String(value));
        }
        if !issues.is_empty() {
            return Err(ConfigError { issues });
        }
        self.env = env;
        Ok(self)
    }

    /// Adds settings saved through the admin API.
    pub fn with_admin(mut self, admin: BTreeMap<String, Value>) -> Self {
        self.admin = admin;
        self
    }

    /// Merges and checks the layers.
    pub fn resolve(&self) -> Result<Resolved, ConfigError> {
        let mut issues = Vec::new();
        let mut values: BTreeMap<&'static str, (Value, Source)> = BTreeMap::new();
        for setting in SETTINGS {
            let (raw, source) = if let Some(v) = self.env.get(setting.key) {
                (v.clone(), Source::Environment)
            } else if let Some(v) = self.admin.get(setting.key) {
                (v.clone(), Source::Admin)
            } else if let Some(v) = self.file.get(setting.key) {
                (v.clone(), Source::File)
            } else {
                let default = match setting.default {
                    DefaultValue::Text(t) => Value::from(t),
                    DefaultValue::Int(i) => Value::from(i),
                    DefaultValue::Flag(b) => Value::from(b),
                };
                (default, Source::Default)
            };
            match check_value(setting, &raw) {
                Ok(value) => {
                    values.insert(setting.key, (value, source));
                }
                Err(issue) => issues.push(issue),
            }
        }
        if !issues.is_empty() {
            return Err(ConfigError { issues });
        }
        let text = |k: &str| values[k].0.as_str().unwrap_or_default().to_string();
        let int = |k: &str| values[k].0.as_i64().unwrap_or_default();
        let data_dir = PathBuf::from(text("server.data_dir"));
        let mut database_url = text("database.url");
        if database_url.is_empty() {
            database_url = default_database_url(&data_dir);
        }
        let ffprobe = text("scan.ffprobe_path");
        let config = Config {
            server_name: text("server.name"),
            bind: text("server.bind").parse().map_err(|_| {
                one_issue(
                    "server.bind",
                    "CONFIG.INVALID_VALUE",
                    "The address could not be read.".into(),
                )
            })?,
            data_dir,
            database_url,
            database_max_connections: int("database.max_connections") as u32,
            log_level: text("logging.level"),
            job_workers: int("jobs.workers") as usize,
            ffprobe_path: (!ffprobe.is_empty()).then(|| PathBuf::from(ffprobe)),
            probe_workers: int("scan.probe_workers") as usize,
            walk_queue_capacity: int("scan.walk_queue_capacity") as usize,
            probe_timeout_secs: int("scan.probe_timeout_secs") as u64,
            trusted_proxies: proxy_list(&text("server.trusted_proxies")),
            public_url: Some(text("server.public_url")).filter(|url| !url.is_empty()),
            limits: Limits {
                window_secs: int("limits.window_secs") as u64,
                api_per_device: int("limits.api_per_device") as u32,
                anonymous_per_address: int("limits.anonymous_per_address") as u32,
                sign_in_per_address: int("limits.sign_in_per_address") as u32,
                sign_in_per_account: int("limits.sign_in_per_account") as u32,
                device_codes_per_address: int("limits.device_codes_per_address") as u32,
                device_codes_per_account: int("limits.device_codes_per_account") as u32,
                password_per_address: int("limits.password_per_address") as u32,
                password_per_account: int("limits.password_per_account") as u32,
                event_tickets_per_address: int("limits.event_tickets_per_address") as u32,
                event_tickets_per_account: int("limits.event_tickets_per_account") as u32,
                pairing_requests_per_address: int("limits.pairing_requests_per_address") as u32,
                passkeys_per_address: int("limits.passkeys_per_address") as u32,
                passkeys_per_account: int("limits.passkeys_per_account") as u32,
                tracked_keys: int("limits.tracked_keys") as usize,
            },
            discovery_advertise: values["discovery.advertise"].0.as_bool() == Some(true),
            segment_cache_max_mb: int("playback.segment_cache_max_mb") as u64,
            watch_folders: values["scan.watch"].0.as_bool() != Some(false),
            reconcile_interval_mins: int("scan.reconcile_interval_mins") as u64,
            web_root: Some(text("web.root"))
                .filter(|root| !root.is_empty())
                .map(PathBuf::from),
            browse_roots: folder_list(&text("library.browse_roots")),
            time_zone: text("server.time_zone"),
        };
        Ok(Resolved {
            config: Arc::new(config),
            values,
        })
    }
}

/// Settings after merging and checking.
#[derive(Debug, Clone)]
pub struct Resolved {
    config: Arc<Config>,
    values: BTreeMap<&'static str, (Value, Source)>,
}

impl Resolved {
    /// The typed settings.
    pub fn config(&self) -> Arc<Config> {
        self.config.clone()
    }

    /// Each setting with its value and source. Secret values come back as `null`.
    pub fn view(&self) -> Vec<SettingView> {
        SETTINGS
            .iter()
            .map(|s| {
                let (value, source) = &self.values[s.key];
                SettingView {
                    key: s.key,
                    value: if s.is_secret {
                        Value::Null
                    } else {
                        value.clone()
                    },
                    source: *source,
                    is_editable: s.is_editable && *source != Source::Environment,
                    is_secret: s.is_secret,
                }
            })
            .collect()
    }
}

/// The current settings, shared across the server. An admin change swaps them atomically.
#[derive(Clone)]
pub struct ConfigHandle {
    inner: Arc<RwLock<(Layers, Resolved)>>,
}

/// One requested change through the admin API. `None` removes the override.
pub type AdminChange = (String, Option<Value>);

impl ConfigHandle {
    /// Wraps checked layers.
    pub fn new(layers: Layers) -> Result<Self, ConfigError> {
        let resolved = layers.resolve()?;
        Ok(Self {
            inner: Arc::new(RwLock::new((layers, resolved))),
        })
    }

    /// The current typed settings.
    pub fn get(&self) -> Arc<Config> {
        self.read().1.config()
    }

    /// The current settings as the admin API shows them.
    pub fn view(&self) -> Vec<SettingView> {
        self.read().1.view()
    }

    /// Checks a set of admin changes without applying them. All or nothing.
    pub fn check_admin_changes(&self, changes: &[AdminChange]) -> Result<Layers, ConfigError> {
        let guard = self.read();
        let mut issues = Vec::new();
        let mut next = guard.0.clone();
        for (key, value) in changes {
            match SETTINGS.iter().find(|s| s.key == key) {
                None => issues.push(unknown_setting(key, "in this request")),
                Some(s) if !s.is_editable => issues.push(ConfigIssue {
                    setting: key.clone(),
                    code: "CONFIG.NOT_EDITABLE",
                    message: format!(
                        "Setting `{key}` can't be changed here. Set it in the config file and restart the server."
                    ),
                }),
                Some(_) if next.env.contains_key(key) => issues.push(ConfigIssue {
                    setting: key.clone(),
                    code: "CONFIG.SET_BY_ENVIRONMENT",
                    message: format!(
                        "Setting `{key}` is fixed by an environment variable. Remove the variable and restart the server to change it here."
                    ),
                }),
                Some(_) => {
                    match value {
                        Some(v) => next.admin.insert(key.clone(), v.clone()),
                        None => next.admin.remove(key),
                    };
                }
            }
        }
        if !issues.is_empty() {
            return Err(ConfigError { issues });
        }
        next.resolve()?;
        Ok(next)
    }

    /// Makes checked layers current. Call after saving them.
    pub fn apply(&self, layers: Layers) -> Result<Arc<Config>, ConfigError> {
        let resolved = layers.resolve()?;
        let config = resolved.config();
        *self.inner.write().unwrap_or_else(|e| e.into_inner()) = (layers, resolved);
        Ok(config)
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, (Layers, Resolved)> {
        self.inner.read().unwrap_or_else(|e| e.into_inner())
    }
}

fn default_database_url(data_dir: &Path) -> String {
    mp_db::sqlite_url(&data_dir.join("server.db"))
}

fn flatten(
    prefix: &str,
    value: &toml::Value,
    out: &mut BTreeMap<String, Value>,
    issues: &mut Vec<ConfigIssue>,
) {
    match value {
        toml::Value::Table(table) => {
            for (key, inner) in table {
                let dotted = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(&dotted, inner, out, issues);
            }
        }
        toml::Value::String(s) => {
            out.insert(prefix.to_string(), Value::from(s.as_str()));
        }
        toml::Value::Integer(i) => {
            out.insert(prefix.to_string(), Value::from(*i));
        }
        toml::Value::Boolean(b) => {
            out.insert(prefix.to_string(), Value::from(*b));
        }
        _ => issues.push(ConfigIssue {
            setting: prefix.to_string(),
            code: "CONFIG.WRONG_TYPE",
            message: format!("Setting `{prefix}` must be text, a whole number, or true or false."),
        }),
    }
}

fn check_known<'a>(
    keys: impl IntoIterator<Item = &'a String>,
    place: &str,
    issues: &mut Vec<ConfigIssue>,
) {
    for key in keys {
        if !SETTINGS.iter().any(|s| s.key == key) {
            issues.push(unknown_setting(key, place));
        }
    }
}

fn unknown_setting(key: &str, place: &str) -> ConfigIssue {
    let suggestion = closest_setting(key)
        .map(|s| format!(" Did you mean `{s}`?"))
        .unwrap_or_default();
    ConfigIssue {
        setting: key.to_string(),
        code: "CONFIG.UNKNOWN_SETTING",
        message: format!("Setting `{key}` {place} isn't one this server knows.{suggestion}"),
    }
}

fn closest_setting(key: &str) -> Option<&'static str> {
    SETTINGS
        .iter()
        .map(|s| (edit_distance(key, s.key), s.key))
        .filter(|(d, _)| *d <= 4)
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            let next = (row[j + 1] + 1).min(row[j] + 1).min(prev + cost);
            prev = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

fn one_issue(setting: &str, code: &'static str, message: String) -> ConfigError {
    ConfigError {
        issues: vec![ConfigIssue {
            setting: setting.into(),
            code,
            message,
        }],
    }
}

fn check_value(setting: &Setting, raw: &Value) -> Result<Value, ConfigIssue> {
    let key = setting.key;
    let shown = || {
        if setting.is_secret {
            "(hidden)".to_string()
        } else {
            raw.to_string()
        }
    };
    let issue = |code, message: String| ConfigIssue {
        setting: key.into(),
        code,
        message,
    };
    let as_text = || match raw {
        Value::String(s) => Ok(s.clone()),
        _ => Err(issue(
            "CONFIG.WRONG_TYPE",
            format!("Setting `{key}` must be text, but it is {}.", shown()),
        )),
    };
    match setting.kind {
        Kind::Text { max_len } => {
            let text = as_text()?;
            let trimmed = text.trim();
            if trimmed.is_empty() || trimmed.chars().count() > max_len {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!("Setting `{key}` must have between 1 and {max_len} characters."),
                ));
            }
            Ok(Value::from(trimmed))
        }
        Kind::Int { min, max } => {
            let number = match raw {
                Value::Number(n) => n.as_i64(),
                Value::String(s) => s.trim().parse().ok(),
                _ => None,
            };
            match number {
                Some(n) if (min..=max).contains(&n) => Ok(Value::from(n)),
                _ => Err(issue(
                    "CONFIG.OUT_OF_RANGE",
                    format!(
                        "Setting `{key}` must be a whole number from {min} to {max}, but it is {}.",
                        shown()
                    ),
                )),
            }
        }
        Kind::Directory => {
            let text = as_text()?;
            let path = Path::new(&text);
            if text.is_empty() || (path.exists() && !path.is_dir()) {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!(
                        "Setting `{key}` must name a folder, but {} isn't one.",
                        shown()
                    ),
                ));
            }
            Ok(Value::from(text))
        }
        // A missing folder isn't an error: the server starts without what it holds, and says so.
        Kind::OptionalFolder => {
            let text = as_text()?;
            if text.len() > 4096 || text.contains('\0') {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!(
                        "Setting `{key}` must be a folder's path, but {} isn't.",
                        shown()
                    ),
                ));
            }
            Ok(Value::from(text))
        }
        Kind::OptionalExecutable => {
            let text = as_text()?;
            if text.is_empty() {
                return Ok(Value::from(text));
            }
            let path = Path::new(&text);
            if !path.is_absolute() {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!(
                        "Setting `{key}` must be a full path to the program, but {} isn't. The server doesn't search your PATH, so it always knows which program it runs.",
                        shown()
                    ),
                ));
            }
            if !path.is_file() {
                return Err(issue(
                    "CONFIG.FILE_NOT_FOUND",
                    format!(
                        "Setting `{key}` points to {}, and no program is there. Install it or correct the path.",
                        shown()
                    ),
                ));
            }
            Ok(Value::from(text))
        }
        Kind::TimeZone => {
            let text = as_text()?;
            let name = text.trim();
            if !name.is_empty() && jiff::tz::TimeZone::get(name).is_err() {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!(
                        "Setting `{key}` must be a time zone name such as Europe/London or America/New_York, \
                         or empty for this computer's own zone, but {} isn't one this computer knows.",
                        shown()
                    ),
                ));
            }
            Ok(Value::from(name))
        }
        Kind::LoopbackAddress => {
            let text = as_text()?;
            let addr: SocketAddr = text.parse().map_err(|_| {
                issue(
                    "CONFIG.INVALID_VALUE",
                    format!("Setting `{key}` must be an address and port like 127.0.0.1:8096, but it is {}.", shown()),
                )
            })?;
            if !addr.ip().is_loopback() {
                return Err(issue(
                    "CONFIG.NOT_LOOPBACK",
                    format!(
                        "Setting `{key}` is {}, but this version has no TLS or wider-network safeguards yet, so it only listens on this computer. Use 127.0.0.1 or [::1].",
                        shown()
                    ),
                ));
            }
            Ok(Value::from(text))
        }
        Kind::PublicUrl => {
            let text = as_text()?;
            let text = text.trim();
            if text.is_empty() {
                return Ok(Value::from(""));
            }
            public_url(text).map(Value::from).ok_or_else(|| {
                issue(
                    "CONFIG.INVALID_VALUE",
                    format!(
                        "Setting `{key}` must be the address people open the server at, such as https://media.example.com or http://localhost:8096, with no path after it, but it is {}.",
                        shown()
                    ),
                )
            })
        }
        Kind::DatabaseUrl => {
            let text = as_text()?;
            let known = text.is_empty()
                || text.starts_with("sqlite:")
                || text.starts_with("postgres:")
                || text.starts_with("postgresql:");
            if !known {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!(
                        "Setting `{key}` must start with sqlite: or postgres:. The value is hidden here because it may hold a password."
                    ),
                ));
            }
            Ok(Value::from(text))
        }
        Kind::ProxyList => {
            let text = as_text()?;
            let bad: Vec<&str> = text
                .split(',')
                .map(str::trim)
                .filter(|t| !t.is_empty() && ProxyRange::parse(t).is_none())
                .collect();
            if let Some(first) = bad.first() {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!(
                        "Setting `{key}` must be a comma-separated list of addresses or ranges like 10.0.0.0/8, but `{first}` isn't one. Leave it empty if no reverse proxy is in front of the server."
                    ),
                ));
            }
            Ok(Value::from(text.trim()))
        }
        Kind::FolderList => {
            let text = as_text()?;
            if text.len() > 16_384 || text.contains('\0') {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!("Setting `{key}` must be a list of folder paths."),
                ));
            }
            if let Some(bad) = folder_list(&text).into_iter().find(|p| {
                !p.is_absolute() || p.components().any(|c| c == std::path::Component::ParentDir)
            }) {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!(
                        "Setting `{key}` must list full folder paths, separated by {}, but `{}` isn't one.",
                        if cfg!(windows) { "`;`" } else { "`:`" },
                        bad.display()
                    ),
                ));
            }
            Ok(Value::from(text.trim()))
        }
        Kind::LogLevel => {
            let text = as_text()?;
            if !["error", "warn", "info", "debug", "trace"].contains(&text.as_str()) {
                return Err(issue(
                    "CONFIG.INVALID_VALUE",
                    format!(
                        "Setting `{key}` must be one of error, warn, info, debug or trace, but it is {}.",
                        shown()
                    ),
                ));
            }
            Ok(Value::from(text))
        }
        Kind::Flag => match raw {
            Value::Bool(b) => Ok(Value::from(*b)),
            // Environment variables are always text.
            Value::String(s) if s.trim() == "true" => Ok(Value::from(true)),
            Value::String(s) if s.trim() == "false" => Ok(Value::from(false)),
            _ => Err(issue(
                "CONFIG.WRONG_TYPE",
                format!(
                    "Setting `{key}` must be true or false, but it is {}.",
                    shown()
                ),
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn resolve(file: &str, env: &[(&str, &str)]) -> Result<Resolved, ConfigError> {
        Layers::default()
            .with_file_text(file)?
            .with_env(env.iter().map(|(k, v)| (k.to_string(), v.to_string())))?
            .resolve()
    }

    fn only_issue(err: ConfigError) -> ConfigIssue {
        assert_eq!(err.issues.len(), 1, "{err}");
        err.issues.into_iter().next().unwrap()
    }

    #[test]
    fn defaults_are_valid_and_loopback() {
        let config = resolve("", &[]).unwrap().config();
        assert!(config.bind.ip().is_loopback());
        assert!(config.ffprobe_path.is_none());
        let expected = Path::new("server-data").join("server.db");
        assert_eq!(config.database_url, mp_db::sqlite_url(&expected));
    }

    #[test]
    fn env_beats_admin_beats_file_beats_default() {
        let layers = Layers::default()
            .with_file_text(
                "[server]\nname = \"file\"\n[scan]\nprobe_workers = 2\nwalk_queue_capacity = 5\n",
            )
            .unwrap()
            .with_env([("MP_SERVER_SERVER__NAME".to_string(), "env".to_string())])
            .unwrap()
            .with_admin(BTreeMap::from([
                ("server.name".to_string(), json!("admin")),
                ("scan.probe_workers".to_string(), json!(3)),
            ]));
        let resolved = layers.resolve().unwrap();
        let config = resolved.config();
        assert_eq!(config.server_name, "env");
        assert_eq!(config.probe_workers, 3);
        assert_eq!(config.walk_queue_capacity, 5);
        assert_eq!(config.job_workers, 2);
        let sources: BTreeMap<_, _> = resolved
            .view()
            .into_iter()
            .map(|v| (v.key, v.source))
            .collect();
        assert_eq!(sources["server.name"], Source::Environment);
        assert_eq!(sources["scan.probe_workers"], Source::Admin);
        assert_eq!(sources["scan.walk_queue_capacity"], Source::File);
        assert_eq!(sources["jobs.workers"], Source::Default);
    }

    #[test]
    fn a_time_zone_is_a_known_name_or_empty() {
        assert_eq!(resolve("", &[]).unwrap().config().time_zone, "");
        let config = resolve("[server]\ntime_zone = \" Europe/London \"\n", &[])
            .unwrap()
            .config();
        assert_eq!(config.time_zone, "Europe/London");
        let wrong = resolve("[server]\ntime_zone = \"Mars/Olympus\"\n", &[]).unwrap_err();
        let issue = only_issue(wrong);
        assert_eq!(issue.setting, "server.time_zone");
        assert_eq!(issue.code, "CONFIG.INVALID_VALUE");
    }

    #[test]
    fn invalid_values_name_the_setting_in_plain_language() {
        let cases = [
            (
                "[scan]\nprobe_workers = 0\n",
                "scan.probe_workers",
                "whole number from 1 to 64",
            ),
            (
                "[scan]\nprobe_workers = \"lots\"\n",
                "scan.probe_workers",
                "whole number",
            ),
            (
                "[logging]\nlevel = \"loud\"\n",
                "logging.level",
                "one of error, warn",
            ),
            (
                "[server]\nbind = \"nope\"\n",
                "server.bind",
                "address and port",
            ),
            (
                "[server]\nname = \"\"\n",
                "server.name",
                "between 1 and 100",
            ),
            (
                "[scan]\nffprobe_path = \"ffprobe\"\n",
                "scan.ffprobe_path",
                "full path",
            ),
            #[cfg(unix)]
            (
                "[scan]\nffprobe_path = \"/no/such/ffprobe\"\n",
                "scan.ffprobe_path",
                "no program is there",
            ),
            (
                "[database]\nurl = \"mysql://x\"\n",
                "database.url",
                "sqlite: or postgres:",
            ),
        ];
        for (file, setting, expected) in cases {
            let issue = only_issue(resolve(file, &[]).unwrap_err());
            assert_eq!(issue.setting, setting, "{file}");
            assert!(
                issue.message.contains(&format!("`{setting}`")),
                "{}",
                issue.message
            );
            assert!(issue.message.contains(expected), "{}", issue.message);
        }
    }

    #[test]
    fn binding_beyond_this_computer_is_refused_for_now() {
        let issue = only_issue(resolve("[server]\nbind = \"0.0.0.0:8096\"\n", &[]).unwrap_err());
        assert_eq!(issue.code, "CONFIG.NOT_LOOPBACK");
        assert!(resolve("[server]\nbind = \"[::1]:8096\"\n", &[]).is_ok());
    }

    #[test]
    fn typos_are_errors_with_a_suggestion() {
        let issue = only_issue(resolve("[scan]\nprobe_worker = 3\n", &[]).unwrap_err());
        assert_eq!(issue.setting, "scan.probe_worker");
        assert!(
            issue.message.contains("Did you mean `scan.probe_workers`?"),
            "{}",
            issue.message
        );
        let issue = only_issue(resolve("", &[("MP_SERVER_SCAN__PROBE_WORKER", "1")]).unwrap_err());
        assert!(
            issue.message.contains("MP_SERVER_SCAN__PROBE_WORKER"),
            "{}",
            issue.message
        );
    }

    #[test]
    fn broken_toml_says_so() {
        let issue = only_issue(resolve("[scan\n", &[]).unwrap_err());
        assert!(
            issue.message.contains("isn't valid TOML"),
            "{}",
            issue.message
        );
    }

    #[test]
    fn all_problems_are_reported_together() {
        let err = resolve("[scan]\nprobe_workers = 0\nprobe_timeout_secs = 0\n", &[]).unwrap_err();
        assert_eq!(err.issues.len(), 2);
    }

    #[test]
    fn env_values_are_checked_like_any_other() {
        let issue = only_issue(resolve("", &[("MP_SERVER_JOBS__WORKERS", "many")]).unwrap_err());
        assert_eq!(issue.setting, "jobs.workers");
        assert_eq!(
            resolve("", &[("MP_SERVER_JOBS__WORKERS", "7")])
                .unwrap()
                .config()
                .job_workers,
            7
        );
    }

    #[test]
    fn secrets_never_appear_in_views_or_errors() {
        let secret = "postgres://user:hunter2@host/db";
        let view = resolve(&format!("[database]\nurl = \"{secret}\"\n"), &[])
            .unwrap()
            .view();
        let row = view.iter().find(|v| v.key == "database.url").unwrap();
        assert_eq!(row.value, Value::Null);
        let err = resolve("[database]\nurl = \"mysql://user:hunter2@host/db\"\n", &[]).unwrap_err();
        assert!(!err.to_string().contains("hunter2"));
    }

    #[test]
    fn admin_changes_are_checked_all_or_nothing() {
        let handle = ConfigHandle::new(
            Layers::default()
                .with_env([(
                    "MP_SERVER_SCAN__PROBE_TIMEOUT_SECS".to_string(),
                    "9".to_string(),
                )])
                .unwrap(),
        )
        .unwrap();

        let good = ("server.name".to_string(), Some(json!("Den")));
        let bad_value = ("scan.probe_workers".to_string(), Some(json!(0)));
        let err = handle
            .check_admin_changes(&[good.clone(), bad_value])
            .unwrap_err();
        assert_eq!(err.issues[0].setting, "scan.probe_workers");
        assert_eq!(handle.get().server_name, "Media server", "nothing applied");

        let code = |key: &str, value: Value| {
            only_issue(
                handle
                    .check_admin_changes(&[(key.to_string(), Some(value))])
                    .unwrap_err(),
            )
            .code
        };
        assert_eq!(
            code("scan.ffprobe_path", json!("/bin/sh")),
            "CONFIG.NOT_EDITABLE"
        );
        assert_eq!(
            code("server.bind", json!("127.0.0.1:1")),
            "CONFIG.NOT_EDITABLE"
        );
        assert_eq!(
            code("scan.probe_timeout_secs", json!(5)),
            "CONFIG.SET_BY_ENVIRONMENT"
        );
        assert_eq!(code("nope", json!(5)), "CONFIG.UNKNOWN_SETTING");

        let layers = handle.check_admin_changes(&[good]).unwrap();
        handle.apply(layers).unwrap();
        assert_eq!(handle.get().server_name, "Den");

        let layers = handle
            .check_admin_changes(&[("server.name".to_string(), None)])
            .unwrap();
        handle.apply(layers).unwrap();
        assert_eq!(
            handle.get().server_name,
            "Media server",
            "removing an override restores"
        );
    }

    #[test]
    fn web_root_is_empty_by_default_and_need_not_exist() {
        assert_eq!(resolve("", &[]).unwrap().config().web_root, None);
        let config = resolve("[web]\nroot = \"/no/such/build\"\n", &[])
            .unwrap()
            .config();
        assert_eq!(config.web_root, Some(PathBuf::from("/no/such/build")));
        let issue = only_issue(resolve("[web]\nroot = 3\n", &[]).unwrap_err());
        assert_eq!(issue.setting, "web.root");
        // Not changeable through the admin API: it decides what code browsers run.
        assert!(
            !SETTINGS
                .iter()
                .find(|s| s.key == "web.root")
                .unwrap()
                .is_editable
        );
    }

    #[test]
    fn the_example_file_is_valid_and_shows_the_defaults() {
        let text = include_str!("../../../config.example.toml");
        let from_file = resolve(text, &[]).unwrap().config();
        let defaults = resolve("", &[]).unwrap().config();
        assert_eq!(from_file, defaults);
    }

    #[test]
    fn trusted_proxies_read_addresses_and_ranges_and_refuse_anything_else() {
        let config = resolve(
            "[server]\ntrusted_proxies = \"10.0.0.0/8, 192.0.2.7 ,fd00::/8\"",
            &[],
        )
        .unwrap()
        .config();
        let has = |ip: &str| {
            let ip: IpAddr = ip.parse().unwrap();
            config.trusted_proxies.iter().any(|r| r.contains(ip))
        };
        assert!(has("10.200.3.4"));
        assert!(
            has("::ffff:10.1.1.1"),
            "a mapped IPv4 address counts as IPv4"
        );
        assert!(has("192.0.2.7"));
        assert!(!has("192.0.2.8"));
        assert!(has("fd12::1"));
        assert!(!has("11.0.0.1"));
        assert!(!has("fe80::1"));
        assert!(
            resolve("", &[])
                .unwrap()
                .config()
                .trusted_proxies
                .is_empty()
        );
        for bad in ["10.0.0.0/33", "proxy.example", "10.0.0.1/x", "::1/129"] {
            let err = resolve(&format!("[server]\ntrusted_proxies = \"{bad}\""), &[]).unwrap_err();
            let issue = only_issue(err);
            assert_eq!(issue.setting, "server.trusted_proxies");
            assert_eq!(issue.code, "CONFIG.INVALID_VALUE");
            assert!(issue.message.contains(bad), "{}", issue.message);
        }
    }

    #[test]
    fn the_public_url_is_one_origin_written_one_way_and_fixed_at_startup() {
        assert_eq!(resolve("", &[]).unwrap().config().public_url, None);
        for (given, kept) in [
            ("https://Media.Example.com", "https://media.example.com"),
            ("https://media.example.com/", "https://media.example.com"),
            ("https://media.example.com:443", "https://media.example.com"),
            (
                "https://media.example.com:8443",
                "https://media.example.com:8443",
            ),
            ("http://localhost:8096", "http://localhost:8096"),
            ("http://localhost:80/", "http://localhost"),
            ("http://192.168.1.20:8096", "http://192.168.1.20:8096"),
            ("https://[::1]:8443", "https://[::1]:8443"),
        ] {
            let config = resolve(&format!("[server]\npublic_url = \"{given}\""), &[])
                .unwrap()
                .config();
            assert_eq!(config.public_url.as_deref(), Some(kept), "{given}");
        }
        for bad in [
            "media.example.com",
            "ftp://media.example.com",
            "https://media.example.com/app",
            "https://media.example.com?x=1",
            "https://sam@media.example.com",
            "https://media.example.com:0",
            "https://media.example.com:99999",
            "https://media..example.com",
            "https://[not-v6]",
            "https://",
        ] {
            let err = resolve(&format!("[server]\npublic_url = \"{bad}\""), &[]).unwrap_err();
            let issue = only_issue(err);
            assert_eq!(issue.setting, "server.public_url", "{bad}");
            assert_eq!(issue.code, "CONFIG.INVALID_VALUE", "{bad}");
        }
        let handle = ConfigHandle::new(Layers::default()).unwrap();
        let err = handle
            .check_admin_changes(&[(
                "server.public_url".into(),
                Some(json!("https://media.example.com")),
            )])
            .unwrap_err();
        assert_eq!(only_issue(err).code, "CONFIG.NOT_EDITABLE");
    }

    #[test]
    fn rate_limits_have_documented_defaults_and_admins_may_change_them() {
        let limits = resolve("", &[]).unwrap().config().limits;
        assert_eq!(limits.window_secs, 60);
        assert_eq!(limits.api_per_device, 600);
        assert_eq!(limits.anonymous_per_address, 120);
        assert_eq!(limits.sign_in_per_address, 30);
        assert_eq!(limits.password_per_account, 10);
        assert_eq!(limits.passkeys_per_address, 60);
        assert_eq!(limits.passkeys_per_account, 30);
        assert_eq!(limits.tracked_keys, 10_000);
        let handle = ConfigHandle::new(Layers::default()).unwrap();
        let next = handle
            .check_admin_changes(&[("limits.api_per_device".into(), Some(json!(50)))])
            .unwrap();
        assert_eq!(handle.apply(next).unwrap().limits.api_per_device, 50);
        for fixed in ["limits.tracked_keys", "server.trusted_proxies"] {
            let err = handle
                .check_admin_changes(&[(fixed.into(), Some(json!("1")))])
                .unwrap_err();
            assert_eq!(only_issue(err).code, "CONFIG.NOT_EDITABLE", "{fixed}");
        }
    }

    #[test]
    fn watching_is_on_unless_turned_off_and_reconcile_runs_every_quarter_hour() {
        let config = resolve("", &[]).unwrap().config();
        assert!(config.watch_folders);
        assert_eq!(config.reconcile_interval_mins, 15);
        let set = "[scan]\nwatch = false\nreconcile_interval_mins = 60\n";
        let config = resolve(set, &[]).unwrap().config();
        assert!(!config.watch_folders);
        assert_eq!(config.reconcile_interval_mins, 60);
        let issue = only_issue(resolve("[scan]\nreconcile_interval_mins = 0\n", &[]).unwrap_err());
        assert_eq!(issue.setting, "scan.reconcile_interval_mins");
    }

    #[test]
    fn advertising_is_off_unless_turned_on_and_takes_only_true_or_false() {
        assert!(!resolve("", &[]).unwrap().config().discovery_advertise);
        let on = "[discovery]\nadvertise = true\n";
        assert!(resolve(on, &[]).unwrap().config().discovery_advertise);
        let env_off = [("MP_SERVER_DISCOVERY__ADVERTISE", "false")];
        assert!(!resolve(on, &env_off).unwrap().config().discovery_advertise);
        let issue = only_issue(resolve("[discovery]\nadvertise = \"yes\"\n", &[]).unwrap_err());
        assert_eq!(issue.setting, "discovery.advertise");
        assert!(issue.message.contains("true or false"), "{}", issue.message);

        let handle = ConfigHandle::new(Layers::default()).unwrap();
        let change = ("discovery.advertise".to_string(), Some(json!(true)));
        handle
            .apply(handle.check_admin_changes(&[change]).unwrap())
            .unwrap();
        assert!(handle.get().discovery_advertise, "an admin can turn it on");
    }

    #[test]
    fn existing_executable_is_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ffprobe");
        std::fs::write(&file, "").unwrap();
        let toml = format!("[scan]\nffprobe_path = {:?}\n", file.display().to_string());
        assert_eq!(
            resolve(&toml, &[]).unwrap().config().ffprobe_path,
            Some(file)
        );
    }
}
