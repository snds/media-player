// Transcode spike: plays HLS URLs through AVPlayerItemVideoOutput with no window and reports status,
// colour tags and pixel codes at the patch centres. Grid: 40-pixel cells at 640 wide, 16 across.
// usage: TranscodeProbe out.json [sdr|hdr|sdr+seek]:URL ...
// With +seek it also seeks to 30 s and reports how long the first new frame took.
import AVFoundation
import CoreMedia
import CoreVideo
import Foundation

let cell = 40, cols = 16, patchCount = 70

func fourCC(_ v: FourCharCode) -> String {
    String(bytes: [24, 16, 8, 0].map { UInt8((v >> $0) & 0xff) }, encoding: .macOSRoman) ?? "?"
}

func samples(_ pb: CVPixelBuffer) -> [[Double]] {
    CVPixelBufferLockBaseAddress(pb, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(pb, .readOnly) }
    let w = CVPixelBufferGetWidth(pb), scale = max(w / (cell * cols), 1)
    let tenBit = CVPixelBufferGetPixelFormatType(pb) == kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
    var out: [[Double]] = []
    for k in 0..<patchCount {
        let x = (k % cols * cell + cell / 2) * scale, y = (k / cols * cell + cell / 2) * scale
        let ly = CVPixelBufferGetBaseAddressOfPlane(pb, 0)! + y * CVPixelBufferGetBytesPerRowOfPlane(pb, 0)
        let lc = CVPixelBufferGetBaseAddressOfPlane(pb, 1)! + (y / 2) * CVPixelBufferGetBytesPerRowOfPlane(pb, 1)
        if tenBit {
            let a = (ly + x * 2).assumingMemoryBound(to: UInt16.self), b = (lc + (x / 2) * 4).assumingMemoryBound(to: UInt16.self)
            out.append([Double(a[0] >> 6), Double(b[0] >> 6), Double(b[1] >> 6)])
        } else {
            let a = (ly + x).assumingMemoryBound(to: UInt8.self), b = (lc + (x / 2) * 2).assumingMemoryBound(to: UInt8.self)
            out.append([Double(a[0]), Double(b[0]), Double(b[1])])
        }
    }
    return out
}

@MainActor
func probe(_ arg: String) async -> [String: Any] {
    let split = arg.split(separator: ":", maxSplits: 1).map(String.init)
    let mode = split[0], url = URL(string: split[1])!
    var r: [String: Any] = ["url": url.absoluteString, "mode": mode]
    let fmt = mode.hasPrefix("hdr") ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange : kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
    let item = AVPlayerItem(url: url)
    let output = AVPlayerItemVideoOutput(pixelBufferAttributes: [kCVPixelBufferPixelFormatTypeKey as String: fmt])
    item.add(output)
    let player = AVPlayer(playerItem: item)
    player.isMuted = true
    player.play()
    let start = Date()
    var firstMs: Int?
    var got: CVPixelBuffer?
    while Date().timeIntervalSince(start) < 20 {
        if item.status == .failed { break }
        let t = item.currentTime()
        if output.hasNewPixelBuffer(forItemTime: t), let pb = output.copyPixelBuffer(forItemTime: t, itemTimeForDisplay: nil) {
            if firstMs == nil { firstMs = Int(Date().timeIntervalSince(start) * 1000) }
            if t.seconds > 0.5 { got = pb; break }
        }
        try? await Task.sleep(for: .milliseconds(15))
    }
    r["status"] = item.status == .readyToPlay ? "readyToPlay" : item.status == .failed ? "failed" : "unknown"
    r["firstFrameMs"] = firstMs ?? -1
    if let pb = got {
        var tags: [String: String] = [:]
        for (name, key) in [("transfer", kCVImageBufferTransferFunctionKey), ("primaries", kCVImageBufferColorPrimariesKey), ("matrix", kCVImageBufferYCbCrMatrixKey)] {
            tags[name] = (CVBufferCopyAttachment(pb, key, nil) as? String) ?? "none"
        }
        tags["st2086"] = CVBufferCopyAttachment(pb, kCVImageBufferMasteringDisplayColorVolumeKey, nil) == nil ? "absent" : "present"
        tags["cll"] = CVBufferCopyAttachment(pb, kCVImageBufferContentLightLevelInfoKey, nil) == nil ? "absent" : "present"
        r["tags"] = tags
        r["pixelFormat"] = fourCC(CVPixelBufferGetPixelFormatType(pb))
        r["size"] = "\(CVPixelBufferGetWidth(pb))x\(CVPixelBufferGetHeight(pb))"
        r["samples"] = samples(pb)
    }
    for t in item.tracks {
        guard let at = t.assetTrack, at.mediaType == .video else { continue }
        for d in (try? await at.load(.formatDescriptions)) ?? [] {
            r["codec"] = fourCC(CMFormatDescriptionGetMediaSubType(d))
        }
        if let c = try? await at.load(.mediaCharacteristics) { r["containsHDRVideo"] = c.contains(.containsHDRVideo) }
    }
    if mode.hasSuffix("+seek"), item.status == .readyToPlay {
        let target = CMTime(seconds: 30, preferredTimescale: 600)
        let t0 = Date()
        let done = await player.seek(to: target, toleranceBefore: .zero, toleranceAfter: .zero)
        var seekMs = -1
        while Date().timeIntervalSince(t0) < 15 {
            let t = item.currentTime()
            if output.hasNewPixelBuffer(forItemTime: t), output.copyPixelBuffer(forItemTime: t, itemTimeForDisplay: nil) != nil, t.seconds >= 29.9 {
                seekMs = Int(Date().timeIntervalSince(t0) * 1000)
                r["seekLandedAt"] = t.seconds
                break
            }
            try? await Task.sleep(for: .milliseconds(10))
        }
        r["seekFinished"] = done
        r["seekMs"] = seekMs
        // Then keep playing, to show segments keep coming on time.
        let from = item.currentTime().seconds
        let t1 = Date()
        while Date().timeIntervalSince(t1) < 8, item.status == .readyToPlay {
            try? await Task.sleep(for: .milliseconds(100))
        }
        r["playedSecondsIn8"] = item.currentTime().seconds - from
        r["stalls"] = item.accessLog()?.events.reduce(0) { $0 + $1.numberOfStalls } ?? -1
    }
    if let e = item.error { r["error"] = "\((e as NSError).domain) \((e as NSError).code) \(e.localizedDescription)" }
    player.pause()
    player.replaceCurrentItem(with: nil)
    return r
}

@main
struct Main {
    static func main() async {
        setbuf(stdout, nil)
        var all: [[String: Any]] = []
        for a in CommandLine.arguments.dropFirst(2) {
            let r = await probe(a)
            print("\(r["url"] ?? "?") \(r["status"] ?? "?") \(r["size"] ?? "-") \(r["tags"] ?? "-")")
            all.append(r)
        }
        let data = try! JSONSerialization.data(withJSONObject: all, options: [.prettyPrinted, .sortedKeys])
        try! data.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
        print("PROBE-DONE")
        exit(0)
    }
}
