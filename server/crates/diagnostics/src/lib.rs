//! Structured JSON logs with a privacy filter (SRV-014).
//!
//! Each log line is one JSON object. Every field of every event and span passes through
//! [`redact`] before it is written, so call sites can't forget. The rule for call sites is still
//! to log IDs, never paths, titles or credentials: the filter is a second line of defence.
//!
//! Session timelines, cause detection and the support bundle will also live in this crate.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, Registry, reload};

pub mod redact;

/// Where log lines go. Tests pass a buffer; the server passes stderr.
pub type LogSink = Arc<Mutex<dyn Write + Send>>;

/// Lets the log level change while the server runs.
#[derive(Clone)]
pub struct LogHandle {
    filter: reload::Handle<EnvFilter, Registry>,
}

impl LogHandle {
    /// Changes the level, for example to `debug`.
    pub fn set_level(&self, level: &str) {
        let _ = self.filter.reload(filter_for(level));
    }
}

fn filter_for(level: &str) -> EnvFilter {
    // Driver internals stay quiet unless they have something to warn about.
    EnvFilter::new(format!("{level},sqlx=warn,hyper=warn"))
}

/// A subscriber that writes redacted JSON lines to `sink`, for tests and for [`init`].
pub fn subscriber(level: &str, sink: LogSink) -> (impl Subscriber + Send + Sync, LogHandle) {
    let (filter, handle) = reload::Layer::new(filter_for(level));
    let subscriber = Registry::default().with(filter).with(JsonLayer { sink });
    (subscriber, LogHandle { filter: handle })
}

/// Installs the global logger, writing to `sink`.
///
/// Also routes panics through the filter, because a panic message can hold a path.
pub fn init(level: &str, sink: LogSink) -> LogHandle {
    let (subscriber, handle) = subscriber(level, sink);
    subscriber.init();
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        tracing::error!(source_location = location, detail = payload, "panic");
    }));
    handle
}

struct JsonLayer {
    sink: LogSink,
}

#[derive(Default)]
struct SpanFields(BTreeMap<String, Value>);

impl<S> Layer<S> for JsonLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut fields = SpanFields::default();
        attrs.record(&mut Redacting(&mut fields.0));
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().insert(fields);
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(id)
            && let Some(fields) = span.extensions_mut().get_mut::<SpanFields>()
        {
            values.record(&mut Redacting(&mut fields.0));
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let mut out = Map::new();
        out.insert("timestamp".into(), Value::from(timestamp()));
        out.insert(
            "level".into(),
            Value::from(event.metadata().level().as_str()),
        );
        out.insert("target".into(), Value::from(event.metadata().target()));
        if let Some(scope) = ctx.event_scope(event) {
            for span in scope.from_root() {
                if let Some(fields) = span.extensions().get::<SpanFields>() {
                    for (key, value) in &fields.0 {
                        out.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        let mut fields = BTreeMap::new();
        event.record(&mut Redacting(&mut fields));
        out.extend(fields);
        let mut line = Value::Object(out).to_string();
        line.push('\n');
        if let Ok(mut sink) = self.sink.lock() {
            let _ = sink.write_all(line.as_bytes());
            let _ = sink.flush();
        }
    }
}

struct Redacting<'a>(&'a mut BTreeMap<String, Value>);

impl Redacting<'_> {
    fn text(&mut self, field: &Field, value: &str) {
        let name = field.name();
        let clean = if redact::is_sensitive_field(name) {
            redact::REDACTED.to_string()
        } else {
            redact::scrub(value).into_owned()
        };
        self.0.insert(name.to_string(), Value::from(clean));
    }

    fn number(&mut self, field: &Field, value: Value) {
        let name = field.name();
        let value = if redact::is_sensitive_field(name) {
            Value::from(redact::REDACTED)
        } else {
            value
        };
        self.0.insert(name.to_string(), value);
    }
}

impl Visit for Redacting<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.text(field, value);
    }
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let mut buf = String::new();
        let _ = write!(buf, "{value:?}");
        self.text(field, &buf);
    }
    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        self.text(field, &value.to_string());
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.number(field, Value::from(value));
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.number(field, Value::from(value));
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.number(field, Value::from(value));
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.number(field, Value::from(value));
    }
}

fn timestamp() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);
    impl Write for Buffer {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn capture(level: &str, body: impl FnOnce(&LogHandle)) -> String {
        let buffer = Buffer::default();
        let sink: LogSink = Arc::new(Mutex::new(buffer.clone()));
        let (subscriber, handle) = subscriber(level, sink);
        tracing::subscriber::with_default(subscriber, || body(&handle));
        String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap()
    }

    #[test]
    fn lines_are_json_with_level_target_and_fields() {
        let out = capture("info", |_| tracing::info!(count = 3, "scan finished"));
        let line: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(line["level"], "INFO");
        assert_eq!(line["message"], "scan finished");
        assert_eq!(line["count"], 3);
        assert!(line["timestamp"].as_str().unwrap().ends_with('Z'));
    }

    #[test]
    fn span_fields_are_included_and_filtered() {
        let out = capture("info", |_| {
            let span = tracing::info_span!("req", correlation_id = "c1", token = "SENTINEL_TOKEN");
            let _guard = span.enter();
            tracing::info!("inside");
        });
        let line: Value = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(line["correlation_id"], "c1");
        assert_eq!(line["token"], redact::REDACTED);
        assert!(!out.contains("SENTINEL_TOKEN"));
    }

    #[test]
    fn tokens_and_passwords_never_reach_the_output() {
        let needle = "S3cretValue";
        let out = capture("trace", |_| {
            tracing::info!(token = needle, "named field");
            tracing::info!(access_token = %needle, "display field");
            tracing::info!(refresh_token = ?needle, "debug field");
            tracing::info!(password = needle, "named field");
            tracing::info!(authorization = %format!("Bearer {needle}"), "named field");
            tracing::info!(api_key = needle, "named field");
            tracing::info!(cookie = needle, "named field");
            tracing::warn!("message Authorization: Bearer {needle}");
            tracing::warn!("message bearer {needle} trailing");
            tracing::warn!("message /api/v1/items?token={needle}&limit=3");
            tracing::warn!("message password={needle}");
            tracing::warn!("message password: \"{needle}\"");
            tracing::warn!(detail = %format!("postgres://user:{needle}@db/x"), "url");
            tracing::warn!(error = ?format!("failed with api_key={needle}"), "debug value");
        });
        assert_eq!(out.lines().count(), 14);
        assert!(!out.contains(needle), "leaked in:\n{out}");
    }

    #[test]
    fn opaque_long_tokens_are_caught_without_a_label() {
        let hex = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
        let jwt = "eyJhbGciOiJub25lIn0.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
        let out = capture("info", |_| {
            tracing::info!("handing out {hex}");
            tracing::info!("handing out {jwt} now");
        });
        assert!(!out.contains(hex));
        assert!(!out.contains("eyJ"), "{out}");
    }

    #[test]
    fn media_paths_never_reach_the_output() {
        let needle = "SecretShowName";
        let unix = format!("/mnt/My Media/{needle} (2019)/{needle} S01E02.mkv");
        let windows = format!(r"D:\Media\{needle}\{needle}.mkv");
        let unc = format!(r"\\nas\share\{needle}.mkv");
        let smb = format!("smb://nas/share/{needle}.mkv");
        let file_url = format!("file:///mnt/{needle}/a.mkv");
        let relative = format!("{needle} S01E02.mkv");
        let out = capture("info", |_| {
            tracing::info!(path = %unix, "named field");
            tracing::info!(file_path = %unix, "named field");
            tracing::info!(relative_path = %relative, "named field");
            tracing::info!(title = needle, "named field");
            tracing::info!("opening {unix} failed");
            tracing::info!("opening {windows} failed");
            tracing::info!("opening {unc} failed");
            tracing::info!("opening {smb} failed");
            tracing::info!("opening {file_url} failed");
            tracing::info!("opening {relative} failed");
            tracing::info!(detail = ?unix, "debug quoted");
            tracing::info!(error = %std::io::Error::other(format!("cannot read {unix}")), "error");
        });
        assert_eq!(out.lines().count(), 12);
        assert!(!out.contains(needle), "leaked in:\n{out}");
    }

    #[test]
    fn routes_and_ids_stay_readable() {
        let out = capture("info", |_| {
            tracing::info!(
                route = "/api/v1/libraries/{library_id}",
                status = 200,
                "request"
            );
            tracing::info!(file_id = "file_01J9ZZZZZZZZZZZZZZZZZZZZZZ", "probed");
        });
        assert!(out.contains("/api/v1/libraries/{library_id}"));
        assert!(out.contains("file_01J9ZZZZZZZZZZZZZZZZZZZZZZ"));
    }

    #[test]
    fn level_can_change_while_running() {
        let out = capture("warn", |handle| {
            tracing::info!("hidden");
            handle.set_level("info");
            tracing::info!("shown");
        });
        assert!(!out.contains("hidden"));
        assert!(out.contains("shown"));
    }
}
