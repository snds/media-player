// Colour-scenarios spike: plays a local clip through AVPlayerItemVideoOutput with no window, and
// reports what macOS hands back: tags and pixel values at known patch centres.
// usage: ColourProbe out.json clip.mp4 ...   Grid must match make_clips.py: 40-pixel cells, 16 across.
import AVFoundation
import CoreMedia
import CoreVideo
import Foundation

func fourCC(_ v: FourCharCode) -> String {
    String(bytes: [24, 16, 8, 0].map { UInt8((v >> $0) & 0xff) }, encoding: .macOSRoman) ?? "?"
}

let cell = 40, cols = 16, patchCount = 70

func centre(_ k: Int, w: Int) -> (Int, Int) {
    let scale = w / (cell * cols)
    return ((k % cols * cell + cell / 2) * max(scale, 1), (k / cols * cell + cell / 2) * max(scale, 1))
}

func tags(_ pb: CVPixelBuffer) -> [String: String] {
    var out: [String: String] = [:]
    for (name, key) in [("transfer", kCVImageBufferTransferFunctionKey), ("primaries", kCVImageBufferColorPrimariesKey),
                        ("matrix", kCVImageBufferYCbCrMatrixKey)] {
        out[name] = (CVBufferCopyAttachment(pb, key, nil) as? String) ?? "none"
    }
    if let m = CVBufferCopyAttachment(pb, kCVImageBufferMasteringDisplayColorVolumeKey, nil) as? Data { out["st2086Bytes"] = "\(m.count)" }
    if let m = CVBufferCopyAttachment(pb, kCVImageBufferContentLightLevelInfoKey, nil) as? Data { out["cllBytes"] = "\(m.count)" }
    if let cs = CVBufferCopyAttachment(pb, kCVImageBufferCGColorSpaceKey, nil) {
        out["cgColorSpace"] = String(describing: cs).prefix(120).description
    }
    return out
}

/// Y and Cb, Cr codes, scaled to 16 bits as stored, or RGBA floats, at each patch centre.
func samples(_ pb: CVPixelBuffer) -> [[Double]] {
    CVPixelBufferLockBaseAddress(pb, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(pb, .readOnly) }
    let w = CVPixelBufferGetWidth(pb)
    let fmt = CVPixelBufferGetPixelFormatType(pb)
    var out: [[Double]] = []
    for k in 0..<patchCount {
        let (x, y) = centre(k, w: w)
        switch fmt {
        case kCVPixelFormatType_64RGBAHalf:
            let p = CVPixelBufferGetBaseAddress(pb)! + y * CVPixelBufferGetBytesPerRow(pb) + x * 8
            let h = p.assumingMemoryBound(to: Float16.self)
            out.append([Double(h[0]), Double(h[1]), Double(h[2])])
        case kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange, kCVPixelFormatType_420YpCbCr10BiPlanarFullRange:
            let ly = CVPixelBufferGetBaseAddressOfPlane(pb, 0)! + y * CVPixelBufferGetBytesPerRowOfPlane(pb, 0) + x * 2
            let lc = CVPixelBufferGetBaseAddressOfPlane(pb, 1)! + (y / 2) * CVPixelBufferGetBytesPerRowOfPlane(pb, 1) + (x / 2) * 4
            let a = ly.assumingMemoryBound(to: UInt16.self), b = lc.assumingMemoryBound(to: UInt16.self)
            out.append([Double(a[0] >> 6), Double(b[0] >> 6), Double(b[1] >> 6)])
        case kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, kCVPixelFormatType_420YpCbCr8BiPlanarFullRange:
            let ly = CVPixelBufferGetBaseAddressOfPlane(pb, 0)! + y * CVPixelBufferGetBytesPerRowOfPlane(pb, 0) + x
            let lc = CVPixelBufferGetBaseAddressOfPlane(pb, 1)! + (y / 2) * CVPixelBufferGetBytesPerRowOfPlane(pb, 1) + (x / 2) * 2
            let a = ly.assumingMemoryBound(to: UInt8.self), b = lc.assumingMemoryBound(to: UInt8.self)
            out.append([Double(a[0]), Double(b[0]), Double(b[1])])
        default:
            return []
        }
    }
    return out
}

/// One playback pass with the given outputs. Each pass gets its own item, because outputs on the
/// same item came back in one shared format.
@MainActor
func pass(_ asset: AVURLAsset, _ outputs: [(String, AVPlayerItemVideoOutput)]) async -> (String, String?, [String: [String: Any]]) {
    let item = AVPlayerItem(asset: asset)
    for (_, o) in outputs { item.add(o) }
    let player = AVPlayer(playerItem: item)
    player.isMuted = true
    player.play()
    var got: [String: [String: Any]] = [:]
    let start = Date()
    while Date().timeIntervalSince(start) < 8, got.count < outputs.count {
        if item.status == .failed { break }
        let t = item.currentTime()
        if t.seconds > 0.2 {
            for (name, o) in outputs where got[name] == nil {
                if let pb = o.copyPixelBuffer(forItemTime: t, itemTimeForDisplay: nil) {
                    got[name] = ["format": fourCC(CVPixelBufferGetPixelFormatType(pb)),
                                 "size": "\(CVPixelBufferGetWidth(pb))x\(CVPixelBufferGetHeight(pb))",
                                 "tags": tags(pb), "samples": samples(pb)]
                }
            }
        }
        if t.seconds > 1.6 { _ = await player.seek(to: .zero) }
        try? await Task.sleep(for: .milliseconds(15))
    }
    let status = item.status == .readyToPlay ? "readyToPlay" : item.status == .failed ? "failed" : "unknown"
    let err = item.error.map { "\(($0 as NSError).domain) \(($0 as NSError).code) \($0.localizedDescription)" }
    player.pause()
    player.replaceCurrentItem(with: nil)
    return (status, err, got)
}

func rgbaOutput(_ prim: String, _ trc: String, _ matrix: String, wide: Bool) -> AVPlayerItemVideoOutput {
    AVPlayerItemVideoOutput(outputSettings: [
        kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_64RGBAHalf,
        AVVideoAllowWideColorKey: wide,
        AVVideoColorPropertiesKey: [AVVideoColorPrimariesKey: prim, AVVideoTransferFunctionKey: trc, AVVideoYCbCrMatrixKey: matrix],
    ])
}

@MainActor
func probe(_ path: String) async -> [String: Any] {
    var report: [String: Any] = ["clip": (path as NSString).lastPathComponent]
    let asset = AVURLAsset(url: URL(fileURLWithPath: path))
    var info: [String: Any] = [:]
    var full = false
    if let tracks = try? await asset.loadTracks(withMediaType: .video), let tr = tracks.first {
        if let chars = try? await tr.load(.mediaCharacteristics) { info["containsHDRVideo"] = chars.contains(.containsHDRVideo) }
        let f = (try? await tr.load(.formatDescriptions)) ?? []
        for d in f {
            info["codec"] = fourCC(CMFormatDescriptionGetMediaSubType(d))
            let atoms = CMFormatDescriptionGetExtension(d, extensionKey: kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms) as? [String: Any]
            info["atoms"] = atoms?.keys.sorted() ?? []
            for (name, key) in [("transfer", kCMFormatDescriptionExtension_TransferFunction), ("primaries", kCMFormatDescriptionExtension_ColorPrimaries),
                                ("matrix", kCMFormatDescriptionExtension_YCbCrMatrix), ("fullRange", kCMFormatDescriptionExtension_FullRangeVideo)] {
                if let v = CMFormatDescriptionGetExtension(d, extensionKey: key) { info[name] = String(describing: v) }
            }
            full = (CMFormatDescriptionGetExtension(d, extensionKey: kCMFormatDescriptionExtension_FullRangeVideo) as? Bool) ?? false
        }
    }
    report["track"] = info
    var outputs: [String: Any] = [:]
    let ycc = full ? kCVPixelFormatType_420YpCbCr10BiPlanarFullRange : kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
    let (status, err, a) = await pass(asset, [("ycc", AVPlayerItemVideoOutput(pixelBufferAttributes: [kCVPixelBufferPixelFormatTypeKey as String: ycc]))])
    a.forEach { outputs[$0.key] = $0.value }
    let (_, _, b) = await pass(asset, [("rgbaDefault", AVPlayerItemVideoOutput(pixelBufferAttributes: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_64RGBAHalf]))])
    b.forEach { outputs[$0.key] = $0.value }
    let (_, _, c) = await pass(asset, [("rgbaPQ2020", rgbaOutput(AVVideoColorPrimaries_ITU_R_2020, AVVideoTransferFunction_SMPTE_ST_2084_PQ, AVVideoYCbCrMatrix_ITU_R_2020, wide: true))])
    c.forEach { outputs[$0.key] = $0.value }
    let (_, _, d) = await pass(asset, [("rgba709", rgbaOutput(AVVideoColorPrimaries_ITU_R_709_2, AVVideoTransferFunction_ITU_R_709_2, AVVideoYCbCrMatrix_ITU_R_709_2, wide: false))])
    d.forEach { outputs[$0.key] = $0.value }
    report["status"] = status
    report["outputs"] = outputs
    report["eligibleForHDR"] = AVPlayer.eligibleForHDRPlayback
    if let err { report["error"] = err }
    return report
}

@main
struct Main {
    static func main() async {
        setbuf(stdout, nil)
        let args = CommandLine.arguments
        var all: [[String: Any]] = []
        for a in args.dropFirst(2) {
            let r = await probe(a)
            print("\(r["clip"] ?? "?"): \(r["status"] ?? "?"), outputs \((r["outputs"] as? [String: Any])?.keys.sorted() ?? [])")
            all.append(r)
        }
        let data = try! JSONSerialization.data(withJSONObject: all, options: [.prettyPrinted, .sortedKeys])
        try! data.write(to: URL(fileURLWithPath: args[1]))
        print("PROBE-DONE")
        exit(0)
    }
}
