//! Stand-in for core `tracks`: audio and subtitle selection.
use crate::decision::UserChoice;
use crate::mediainfo::*;

fn lang_rank(langs: &[String], l: Option<&str>) -> i32 {
    let Some(l) = l else { return -1 };
    let l3 = l.to_ascii_lowercase();
    for (i, p) in langs.iter().enumerate() {
        let p = p.to_ascii_lowercase();
        if p == l3 || p.get(..2) == l3.get(..2) { return 100 - i as i32; }
    }
    0
}
pub fn pick_audio(list: &[AudioStream], c: &UserChoice) -> Option<u32> {
    if let Some(i) = c.audio { if list.iter().any(|a| a.index == i) { return Some(i); } }
    list.iter().max_by_key(|a| {
        let mut s = lang_rank(&c.preferred_langs, a.language.as_deref()) * 100;
        if a.default { s += 500; }
        if a.commentary { s -= 5000; }
        if a.descriptive { s -= 4000; }
        s += a.channels as i32 * 10;
        if a.objects { s += 40; }
        s
    }).map(|a| a.index)
}
pub fn pick_sub(list: &[SubStream], audio: Option<&AudioStream>, c: &UserChoice) -> Option<u32> {
    if let Some(i) = c.sub { if list.iter().any(|s| s.index == i) { return Some(i); } }
    let audio_lang = audio.and_then(|a| a.language.as_deref());
    let foreign = lang_rank(&c.preferred_langs, audio_lang) <= 0;
    let want = c.subs_always || foreign;
    list.iter().filter(|s| want || s.forced).max_by_key(|s| {
        let mut r = lang_rank(&c.sub_langs, s.language.as_deref()) * 10;
        if s.forced && !want { r += 500; }
        if s.hearing_impaired { r -= 5; }
        if matches!(s.format, SubFormat::Ass | SubFormat::Srt | SubFormat::WebVtt) { r += 3; }
        r
    }).filter(|s| want || s.forced).map(|s| s.index)
}
