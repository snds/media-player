//! Stand-in for core `i18n`: real Fluent bundle with the reason and error strings.
use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::langid;

const FTL: &str = include_str!("en.ftl");
pub struct I18n { b: FluentBundle<FluentResource> }
impl I18n {
    pub fn new() -> Self {
        let r = FluentResource::try_new(FTL.to_owned()).unwrap_or_else(|(r, _)| r);
        let mut b = FluentBundle::new(vec![langid!("en-GB")]);
        b.set_use_isolating(false);
        let _ = b.add_resource(r);
        I18n { b }
    }
    pub fn format(&self, key: &str, args: &[(String, serde_json::Value)]) -> String {
        let Some(msg) = self.b.get_message(key) else { return key.to_owned() };
        let Some(p) = msg.value() else { return key.to_owned() };
        let mut fa = FluentArgs::new();
        for (k, v) in args {
            match v {
                serde_json::Value::Number(n) => fa.set(k.clone(), FluentValue::from(n.as_f64().unwrap_or(0.0))),
                serde_json::Value::String(s) => fa.set(k.clone(), FluentValue::from(s.clone())),
                _ => {}
            }
        }
        let mut errs = vec![];
        self.b.format_pattern(p, Some(&fa), &mut errs).into_owned()
    }
}
