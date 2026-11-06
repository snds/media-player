//! The conversion against upstream's own expected output, and what happens to every other byte.
//! These run everywhere: they need no FFmpeg. `fixtures/upstream/SOURCE.txt` says where the samples
//! came from.

use dolby_vision::rpu::dovi_rpu::DoviRpu;
use mp_dovi::synth::{
    self, FEL_ORIG, FEL_TO_81, Fault, Layer, MEL_ORIG, MEL_TO_81, PROFILE_4, PROFILE_5, PROFILE_8,
    p7_clip, p7_clip_with_other_track, rpu_nal,
};
use mp_dovi::{
    ConvertError, DoviConfig, FelMapping, FrameFault, MAX_ELEMENT_BYTES, Options, StreamRewriter,
    convert_rpu_nal, nal_units, read_video_packets,
};

fn convert(file: &[u8]) -> Result<Vec<u8>, ConvertError> {
    convert_chunked(file, 64 * 1024)
}

fn convert_chunked(file: &[u8], chunk: usize) -> Result<Vec<u8>, ConvertError> {
    let mut rewriter = StreamRewriter::new(Options::default());
    let mut out = vec![];
    for piece in file.chunks(chunk) {
        rewriter.push(piece, &mut out)?;
    }
    rewriter.finish()?;
    Ok(out)
}

fn nal_kind(nal: &[u8]) -> u8 {
    (nal[0] >> 1) & 0x3f
}

#[test]
fn mel_matches_upstreams_expected_bytes() {
    let out = convert_rpu_nal(&rpu_nal(MEL_ORIG), Options::default()).unwrap();
    assert_eq!(out, rpu_nal(MEL_TO_81));
}

#[test]
fn fel_at_the_default_setting_matches_upstreams_expected_bytes() {
    let out = convert_rpu_nal(&rpu_nal(FEL_ORIG), Options::default()).unwrap();
    assert_eq!(out, rpu_nal(FEL_TO_81));
    let parsed = DoviRpu::parse_unspec62_nalu(&out).unwrap();
    assert_eq!(parsed.dovi_profile, 8);
}

/// SRV-250's setting really changes FEL, and MEL doesn't care. If the two ever gave the same bytes,
/// the setting would be doing nothing and no one would notice.
#[test]
fn the_fel_setting_changes_fel_and_not_mel() {
    let flat = Options::default().with_fel_mapping(FelMapping::Flatten);
    let out = convert_rpu_nal(&rpu_nal(FEL_ORIG), flat).unwrap();
    assert_ne!(out, rpu_nal(FEL_TO_81));
    assert_eq!(DoviRpu::parse_unspec62_nalu(&out).unwrap().dovi_profile, 8);
    assert_eq!(
        convert_rpu_nal(&rpu_nal(MEL_ORIG), flat).unwrap(),
        rpu_nal(MEL_TO_81)
    );
}

/// Trims survive, which is what a viewer would see lost first. Compared block by block, in order.
#[test]
fn display_metadata_is_kept() {
    for sample in [MEL_ORIG, FEL_ORIG] {
        let before = DoviRpu::parse_unspec62_nalu(&rpu_nal(sample)).unwrap();
        let out = convert_rpu_nal(&rpu_nal(sample), Options::default()).unwrap();
        let after = DoviRpu::parse_unspec62_nalu(&out).unwrap();
        let blocks = |r: &DoviRpu| {
            format!(
                "{:?}",
                r.vdr_dm_data.as_ref().map(|d| d.cmv29_metadata.clone())
            )
        };
        assert_eq!(blocks(&before), blocks(&after));
    }
}

#[test]
fn other_profiles_are_refused_not_passed_through() {
    for (sample, profile) in [(PROFILE_8, 8), (PROFILE_5, 5), (PROFILE_4, 4)] {
        assert_eq!(
            convert_rpu_nal(&rpu_nal(sample), Options::default()),
            Err(FrameFault::RpuProfile(profile))
        );
    }
}

#[test]
fn a_whole_stream_converts_frame_for_frame_with_nothing_else_touched() {
    for layer in [Layer::Mel, Layer::Fel] {
        let source = p7_clip(layer, &[]).unwrap();
        let out = convert(&source).unwrap();
        let before = read_video_packets(&source).unwrap();
        let after = read_video_packets(&out).unwrap();
        let frames = before.packets.len();
        assert_eq!(frames, 216);
        assert_eq!(after.packets.len(), frames);
        let want_rpu = rpu_nal(layer.known_answer());
        for ((t0, key0, p0), (t1, key1, p1)) in before.packets.iter().zip(&after.packets) {
            assert_eq!((t0, key0), (t1, key1));
            let old: Vec<&[u8]> = nal_units(p0, 4).map(Result::unwrap).collect();
            let new: Vec<&[u8]> = nal_units(p1, 4).map(Result::unwrap).collect();
            // Same picture NAL units, same bytes, same order. The enhancement layer and old RPU go.
            let keep: Vec<&[u8]> = old
                .iter()
                .copied()
                .filter(|n| nal_kind(n) != 62 && nal_kind(n) != 63)
                .collect();
            assert!(
                old.iter().any(|n| nal_kind(n) == 63),
                "the test clip is wrong"
            );
            assert_eq!(new.len(), keep.len() + 1);
            assert_eq!(&new[..keep.len()], keep.as_slice());
            assert_eq!(new[keep.len()], want_rpu.as_slice());
        }
    }
}

#[test]
fn frames_in_block_groups_convert_and_keep_what_sits_beside_them() {
    let source = synth::p7_clip_in_block_groups(Layer::Fel).unwrap();
    let out = convert(&source).unwrap();
    let got = read_video_packets(&out).unwrap();
    assert_eq!(got.packets.len(), 216);
    let rpu = rpu_nal(FEL_TO_81);
    for (_, _, packet) in &got.packets {
        assert!(nal_units(packet, 4).any(|n| n.unwrap() == rpu.as_slice()));
        assert!(nal_units(packet, 4).all(|n| nal_kind(n.unwrap()) != 63));
    }
    // A BlockDuration of 42: its ID, a one-byte length, the value.
    let duration = [0x9b, 0x81, 42];
    let count = out.windows(3).filter(|w| *w == duration).count();
    assert!(count >= 216, "{count}");
}

#[test]
fn timestamps_out_of_decode_order_stay_out_of_order() {
    let source = p7_clip(Layer::Mel, &[]).unwrap();
    let after = read_video_packets(&convert(&source).unwrap()).unwrap();
    let times: Vec<i64> = after.packets.iter().map(|p| p.0).collect();
    assert!(
        times.windows(2).any(|w| w[1] < w[0]),
        "the test clip has no B-frames, so this proves nothing"
    );
}

#[test]
fn how_the_bytes_are_chopped_up_makes_no_difference() {
    let source = p7_clip(Layer::Fel, &[]).unwrap();
    let whole = convert_chunked(&source, source.len()).unwrap();
    for chunk in [1, 7, 4096] {
        assert_eq!(convert_chunked(&source, chunk).unwrap(), whole, "{chunk}");
    }
}

#[test]
fn the_config_becomes_profile_8_compatibility_1() {
    let out = convert(&p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let dvvc = out.windows(4).position(|w| w == b"dvvC");
    assert!(dvvc.is_some(), "no dvvC mapping type");
    assert!(!out.windows(4).any(|w| w == b"dvcC"));
    let record = DoviConfig::profile7_record(6);
    let want = DoviConfig::converted_record(&record).unwrap();
    assert!(out.windows(want.len()).any(|w| w == want.as_slice()));
    let parsed = DoviConfig::parse(&want).unwrap();
    assert_eq!((parsed.profile, parsed.compatibility), (8, 1));
    assert!(!parsed.el_present && parsed.bl_present && parsed.rpu_present);
}

#[test]
fn every_other_track_passes_through_unchanged() {
    let source = p7_clip_with_other_track(Layer::Fel).unwrap();
    let out = convert(&source).unwrap();
    let mut found = 0;
    for n in 0..216 {
        let payload = synth::other_track_payload(n);
        if out.windows(payload.len()).any(|w| w == payload.as_slice()) {
            found += 1;
        }
    }
    assert_eq!(found, 216);
    assert_eq!(read_video_packets(&out).unwrap().packets.len(), 216);
}

#[test]
fn counts_say_what_happened() {
    let source = p7_clip(Layer::Fel, &[]).unwrap();
    let mut rewriter = StreamRewriter::new(Options::default());
    let mut out = vec![];
    rewriter.push(&source, &mut out).unwrap();
    let stats = rewriter.finish().unwrap();
    assert_eq!(stats.frames, 216);
    assert_eq!(stats.fel_frames, 216);
    assert_eq!(stats.mel_frames, 0);
    assert!(stats.enhancement_nals_dropped >= 216);
    assert!(stats.enhancement_bytes_dropped > 0);
}

/// Each of these must stop the stream. Passing any of them along is the failure this is here for.
#[test]
fn a_stream_that_cant_be_converted_stops_with_a_reason() {
    let at = |frame: u64, fault: FrameFault| ConvertError::Frame { frame, fault };
    let is_bad_rpu = |e: &ConvertError| {
        matches!(
            e,
            ConvertError::Frame {
                frame: 30,
                fault: FrameFault::BadRpu(_)
            }
        )
    };
    let refused = |faults: &[Fault]| convert(&p7_clip(Layer::Mel, faults).unwrap()).unwrap_err();
    assert_eq!(refused(&[Fault::NoRpu(30)]), at(30, FrameFault::NoRpu));
    assert!(is_bad_rpu(&refused(&[Fault::BrokenRpu(30)])));
    for (sample, profile) in [(PROFILE_8, 8), (PROFILE_5, 5), (PROFILE_4, 4)] {
        assert_eq!(
            refused(&[Fault::OtherRpu(30, sample)]),
            at(30, FrameFault::RpuProfile(profile))
        );
    }
    assert_eq!(
        refused(&[Fault::TwoRpus(30)]),
        at(30, FrameFault::SeveralRpus(2))
    );
    assert_eq!(refused(&[Fault::Laced(30)]), at(30, FrameFault::Laced));
    assert_eq!(
        refused(&[Fault::BadNalLength(30)]),
        at(30, FrameFault::BadNalLength)
    );
    assert_eq!(
        refused(&[Fault::OtherLayer(30)]),
        at(30, FrameFault::OtherLayer(1))
    );
    assert_eq!(refused(&[Fault::NoConfig]), ConvertError::NoDolbyVision);
    assert_eq!(
        refused(&[Fault::ConfigProfile(8)]),
        ConvertError::WrongProfile(8)
    );
    assert_eq!(
        refused(&[Fault::ConfigProfile(5)]),
        ConvertError::WrongProfile(5)
    );
}

#[test]
fn nothing_from_the_bad_frames_cluster_gets_out() {
    let source = p7_clip(Layer::Mel, &[Fault::NoRpu(30)]).unwrap();
    let mut rewriter = StreamRewriter::new(Options::default());
    let mut out = vec![];
    rewriter.push(&source, &mut out).unwrap_err();
    // Everything out is whole and converted, and it stops before the cluster holding frame 30.
    let got = read_video_packets(&out).unwrap();
    assert!(got.packets.len() <= 30, "{}", got.packets.len());
    let rpu = rpu_nal(MEL_TO_81);
    for (_, _, packet) in &got.packets {
        assert!(nal_units(packet, 4).any(|n| n.unwrap() == rpu.as_slice()));
    }
}

fn first_key_with_leading_frames(whole: &mp_dovi::VideoPackets) -> usize {
    whole
        .packets
        .iter()
        .enumerate()
        .skip(1)
        .find(|(n, p)| p.1 && whole.packets[n + 1].0 < p.0)
        .map(|(n, _)| n)
        .expect("the clip has no keyframe with leading frames, so this proves nothing")
}

/// A run opening on a keyframe with RASL frames, as after a seek and at the start of a real film.
/// Those frames go, and nothing else does: later keyframes' RASL frames stay.
#[test]
fn only_the_rasl_frames_of_a_runs_first_keyframe_are_left_out() {
    let whole = read_video_packets(&p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let key = first_key_with_leading_frames(&whole);
    let source = synth::p7_clip_from_frame(Layer::Mel, key).unwrap();
    let mut rewriter = StreamRewriter::new(Options::default());
    let mut out = vec![];
    rewriter.push(&source, &mut out).unwrap();
    let stats = rewriter.finish().unwrap();
    let got = read_video_packets(&out).unwrap();
    let opening = &whole.packets[key..];
    let leading = opening[1..]
        .iter()
        .take_while(|p| p.0 < opening[0].0)
        .count();
    assert!(leading > 0);
    assert_eq!(stats.undecodable_leading_dropped, leading as u64);
    let want: Vec<(i64, bool)> = std::iter::once(&opening[0])
        .chain(&opening[1 + leading..])
        .map(|p| (p.0, p.1))
        .collect();
    let times: Vec<(i64, bool)> = got.packets.iter().map(|p| (p.0, p.1)).collect();
    assert_eq!(times, want);
    assert!(
        times.windows(2).skip(1).any(|w| w[1].1 && w[1].0 > w[0].0),
        "no later keyframe to check"
    );
}

/// RADL frames can be decoded from the keyframe alone, so they're film, and they stay.
#[test]
fn radl_frames_at_a_runs_start_stay() {
    let whole = read_video_packets(&p7_clip(Layer::Mel, &[]).unwrap()).unwrap();
    let key = first_key_with_leading_frames(&whole);
    let source = synth::p7_clip_from_frame_with_radl(Layer::Mel, key).unwrap();
    let mut rewriter = StreamRewriter::new(Options::default());
    let mut out = vec![];
    rewriter.push(&source, &mut out).unwrap();
    let stats = rewriter.finish().unwrap();
    assert_eq!(stats.undecodable_leading_dropped, 0);
    assert_eq!(stats.frames, (whole.packets.len() - key) as u64);
}

#[test]
fn every_slice_of_every_frame_survives() {
    for layer in [Layer::Mel, Layer::Fel] {
        let source = synth::p7_clip_multi_slice(layer, 8).unwrap();
        let before = read_video_packets(&source).unwrap();
        let after = read_video_packets(&convert(&source).unwrap()).unwrap();
        assert_eq!(after.packets.len(), before.packets.len());
        let slices = |p: &[u8]| -> Vec<Vec<u8>> {
            nal_units(p, 4)
                .map(Result::unwrap)
                .filter(|n| nal_kind(n) <= 31)
                .map(<[u8]>::to_vec)
                .collect()
        };
        for (a, b) in before.packets.iter().zip(&after.packets) {
            assert_eq!(slices(&a.2).len(), 8);
            assert_eq!(slices(&a.2), slices(&b.2));
        }
    }
}

#[test]
fn not_matroska_and_a_cut_off_stream_are_errors() {
    assert_eq!(
        convert(b"\x7cthis is not matroska"),
        Err(ConvertError::NotMatroska)
    );
    let source = p7_clip(Layer::Mel, &[]).unwrap();
    assert_eq!(
        convert(&source[..source.len() - 10]),
        Err(ConvertError::Truncated)
    );
    assert_eq!(convert(&source[..60]), Err(ConvertError::Truncated));
}

#[test]
fn a_cluster_with_no_length_is_refused() {
    let mut file = vec![];
    let source = p7_clip(Layer::Mel, &[]).unwrap();
    let cluster = source
        .windows(4)
        .position(|w| w == [0x1f, 0x43, 0xb6, 0x75])
        .unwrap();
    file.extend_from_slice(&source[..cluster + 4]);
    file.extend_from_slice(&[0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
    let mut out = vec![];
    assert_eq!(
        StreamRewriter::new(Options::default()).push(&file, &mut out),
        Err(ConvertError::UnknownSize("a Cluster"))
    );
}

#[test]
fn memory_stays_near_one_cluster_and_an_oversized_element_is_refused() {
    let source = p7_clip(Layer::Fel, &[]).unwrap();
    let mut rewriter = StreamRewriter::new(Options::default());
    let mut out = vec![];
    // The film gets repeated in spirit: feed the clusters many times over and hand the output away.
    let first_cluster = source
        .windows(4)
        .position(|w| w == [0x1f, 0x43, 0xb6, 0x75])
        .unwrap();
    rewriter.push(&source[..first_cluster], &mut out).unwrap();
    let clusters = &source[first_cluster..];
    for _ in 0..200 {
        for piece in clusters.chunks(16 * 1024) {
            out.clear();
            rewriter.push(piece, &mut out).unwrap();
        }
    }
    let stats = rewriter.finish().unwrap();
    assert_eq!(stats.frames, 216 * 200);
    // Each cluster here is 36 frames of a 128x72 clip. The limit is its size and one chunk over.
    assert!(
        stats.peak_buffered_bytes < 64 * 1024,
        "held {} bytes",
        stats.peak_buffered_bytes
    );

    let mut huge = vec![];
    huge.extend_from_slice(&source[..first_cluster]);
    huge.extend_from_slice(&[0x1f, 0x43, 0xb6, 0x75, 0x08, 0x10, 0, 0, 0]);
    let mut out = vec![];
    let err = StreamRewriter::new(Options::default())
        .push(&huge, &mut out)
        .unwrap_err();
    assert!(
        matches!(err, ConvertError::TooLarge(n) if n > MAX_ELEMENT_BYTES),
        "{err}"
    );
}
