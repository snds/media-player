//! Throwaway spike for CORE-004 and CORE-097. Not product code.
//! JSON in, JSON out, the transport core/01 section 5.2 plans for a worker host.
pub mod capabilities;
pub mod decision;
pub mod mediainfo;
pub mod tracks;
#[cfg(feature = "app")] pub mod full_extra_gate {}
#[cfg(feature = "full")] pub mod full_extra;
#[cfg(feature = "app")] pub mod i18n;
#[cfg(feature = "app")] pub mod player;
#[cfg(feature = "app")] pub mod runtime;
#[cfg(feature = "app")] pub mod screens;
#[cfg(feature = "app")] pub mod search;

use wasm_bindgen::prelude::*;

fn err(e: impl ToString) -> JsError { JsError::new(&e.to_string()) }

#[wasm_bindgen]
pub fn core_abi() -> String {
    let f = if cfg!(feature = "full") { "full" } else if cfg!(feature = "app") { "tv-lite" } else { "decision-only" };
    format!("spike-0.1 {f}")
}
/// One call of `decision` plus `mediainfo`. Inputs are JSON strings.
#[wasm_bindgen]
pub fn decide_json(surface: &str, year: u16, model: &str, probe_json: &str) -> Result<String, JsError> {
    use capabilities::*;
    let s = match surface { "tizen" => SurfaceId::Tizen, "vega" => SurfaceId::Vega, _ => SurfaceId::Webos };
    let caps = model_table(s, year, model);
    let v: serde_json::Value = serde_json::from_str(probe_json).map_err(err)?;
    let m = mediainfo::from_probe(&v).map_err(err)?;
    let c = decision::UserChoice { item_url: "https://srv/item/1".into(), preferred_langs: vec!["en".into()], sub_langs: vec!["en".into()], ..Default::default() };
    let p = decision::decide(&caps, &m, &decision::Policy { allow_burn_in: true, ..Default::default() }, &c).map_err(err)?;
    serde_json::to_string(&p).map_err(err)
}
#[wasm_bindgen]
pub fn parse_codec_json(s: &str) -> Result<String, JsError> {
    serde_json::to_string(&mediainfo::parse_codec_string(s).map_err(err)?).map_err(err)
}
#[wasm_bindgen]
pub fn sniff_json(bytes: &[u8]) -> Result<String, JsError> {
    serde_json::to_string(&mediainfo::sniff(bytes)).map_err(err)
}

#[cfg(feature = "app")]
#[wasm_bindgen]
pub struct AppCore { inner: runtime::Core }
#[cfg(feature = "app")]
#[wasm_bindgen]
impl AppCore {
    #[wasm_bindgen(constructor)]
    pub fn new(config_json: &str) -> Result<AppCore, JsError> {
        let v: serde_json::Value = serde_json::from_str(config_json).map_err(err)?;
        Ok(AppCore { inner: runtime::Core::new(&v) })
    }
    pub fn dispatch(&mut self, action_json: &str) -> Result<(), JsError> {
        let a: runtime::Action = serde_json::from_str(action_json).map_err(err)?;
        self.inner.dispatch(a).map_err(err)
    }
    pub fn snapshot(&self, screen: &str) -> Result<String, JsError> { self.inner.snapshot(screen).map_err(err) }
    pub fn format(&self, key: &str, args_json: &str) -> Result<String, JsError> {
        let m: serde_json::Map<String, serde_json::Value> = serde_json::from_str(args_json).map_err(err)?;
        let a: Vec<(String, serde_json::Value)> = m.into_iter().collect();
        Ok(self.inner.i18n.format(key, &a))
    }
    pub fn stats(&self) -> String { self.inner.stats().to_string() }
}
#[cfg(feature = "full")]
#[wasm_bindgen]
pub fn full_extras(q: &str) -> String {
    let (rest, f) = search::parse_query_filters(q);
    format!("{rest} {f:?} sqlite {}", full_extra::sqlite_version())
}

#[cfg(test)]
mod tests {
    use super::*;
    use capabilities::*;
    #[test]
    fn codec_strings() {
        let c = mediainfo::parse_codec_string("hvc1.2.4.L153.B0").unwrap();
        assert_eq!(c.video, Some(mediainfo::VideoCodec::Hevc));
        assert_eq!(c.bit_depth, Some(10));
        assert_eq!(c.level, Some(5.1));
        assert_eq!(mediainfo::parse_codec_string("dvhe.08.06").unwrap().dv_profile, Some(8));
        assert!(mediainfo::parse_codec_string("nope.1").is_err());
    }
    fn probe() -> serde_json::Value { serde_json::from_str(include_str!("../harness/sample-probe.json")).unwrap() }
    #[test]
    fn samsung_gets_remux_and_no_dv() {
        let m = mediainfo::from_probe(&probe()).unwrap();
        let caps = model_table(SurfaceId::Tizen, 2021, "UE55");
        let p = decision::decide(&caps, &m, &Default::default(), &decision::UserChoice { item_url: "u".into(), ..Default::default() }).unwrap();
        assert!(p.reasons.iter().any(|r| r.code == decision::ReasonCode::AUDIO_CODEC_UNSUPPORTED), "{:?}", p.reasons);
        assert!(p.reasons.iter().any(|r| r.code == decision::ReasonCode::DV_FEL_DROPPED), "{:?}", p.reasons);
    }
}
