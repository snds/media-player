// SRV-002 spike: plays an HLS URL in AVPlayer and reports what actually comes out.
import AVFoundation
import CoreMedia
import CoreVideo
import Foundation

func fourCC(_ v: FourCharCode) -> String {
    String(bytes: [24, 16, 8, 0].map { UInt8((v >> $0) & 0xff) }, encoding: .macOSRoman) ?? "?"
}

@MainActor
func probe(_ url: URL) async {
    print("=== \(url.lastPathComponent)")
    let item = AVPlayerItem(url: url)
    let output = AVPlayerItemVideoOutput(pixelBufferAttributes: [
        kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
    ])
    item.add(output)
    let player = AVPlayer(playerItem: item)
    player.isMuted = true
    player.play()
    let start = Date()
    var firstFrameMs: Int?
    var transfer = "none", primaries = "none", pixelFormat = "none", size = "none"
    while Date().timeIntervalSince(start) < 15 {
        if item.status == .failed { break }
        if player.currentTime().seconds >= 6, firstFrameMs != nil { break }
        let t = item.currentTime()
        if output.hasNewPixelBuffer(forItemTime: t), let pb = output.copyPixelBuffer(forItemTime: t, itemTimeForDisplay: nil) {
            if firstFrameMs == nil { firstFrameMs = Int(Date().timeIntervalSince(start) * 1000) }
            transfer = (CVBufferCopyAttachment(pb, kCVImageBufferTransferFunctionKey, nil) as? String) ?? "none"
            primaries = (CVBufferCopyAttachment(pb, kCVImageBufferColorPrimariesKey, nil) as? String) ?? "none"
            pixelFormat = fourCC(CVPixelBufferGetPixelFormatType(pb))
            size = "\(CVPixelBufferGetWidth(pb))x\(CVPixelBufferGetHeight(pb))"
        }
        try? await Task.sleep(for: .milliseconds(20))
    }
    print("status: \(item.status == .readyToPlay ? "readyToPlay" : item.status == .failed ? "failed" : "unknown"), reached \(String(format: "%.1f", player.currentTime().seconds)) s")
    print("first frame: \(firstFrameMs.map { "\($0) ms" } ?? "never")")
    print("frame: \(size), format \(pixelFormat), transfer \(transfer), primaries \(primaries)")
    print("presentationSize: \(item.presentationSize)")
    print("HDR playback eligible: \(AVPlayer.eligibleForHDRPlayback)")
    if item.status != .failed, let asset = item.asset as? AVURLAsset, let variants = try? await asset.load(.variants) {
        for v in variants {
            print("variant: range \(v.videoAttributes?.videoRange.rawValue ?? "none"), codecs \(v.videoAttributes?.codecTypes.map { fourCC($0) } ?? [])")
        }
    }
    for t in item.tracks {
        guard let at = t.assetTrack else { continue }
        let f = (try? await at.load(.formatDescriptions)) ?? []
        for d in f {
            let atoms = CMFormatDescriptionGetExtension(d, extensionKey: kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms) as? [String: Any]
            print("track \(at.mediaType.rawValue): \(fourCC(CMFormatDescriptionGetMediaSubType(d))), atoms \(atoms?.keys.sorted() ?? [])")
        }
    }
    if let e = item.error { print("error: \(e.localizedDescription) | \((e as NSError).domain) \((e as NSError).code)") }
    if let log = item.errorLog() {
        for ev in log.events.prefix(3) { print("errorLog: \(ev.errorStatusCode) \(ev.errorComment ?? "")") }
    }
    player.pause()
    player.replaceCurrentItem(with: nil)
}

@main
struct Main {
    static func main() async {
        setbuf(stdout, nil)
        for a in CommandLine.arguments.dropFirst() { await probe(URL(string: a)!) }
        print("PROBE-DONE")
        exit(0)
    }
}
