// SRV-081: jumps straight into an HLS stream in AVPlayer, with no window, and measures where it lands,
// what it shows first and how long that takes. Each jump is compared with playing the same place
// continuously from further back, frame by frame, on a coarse grid of brightness numbers held in memory.
// Nothing about a picture leaves this process except how different two of them were.
//
// usage: DvJumpProbe out.json URL frame_seconds label:seconds [label:seconds ...]
// frame_seconds is one frame's length, to say how many frames apart things landed.
import AVFoundation
import CoreMedia
import CoreVideo
import Foundation

let gridW = 96, gridH = 54

/// A coarse grid of luma values. Enough to tell two decoded frames apart. Never leaves this process.
func grid(_ pb: CVPixelBuffer) -> [Int32] {
    CVPixelBufferLockBaseAddress(pb, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(pb, .readOnly) }
    let w = CVPixelBufferGetWidth(pb), h = CVPixelBufferGetHeight(pb)
    let base = CVPixelBufferGetBaseAddressOfPlane(pb, 0)!
    let row = CVPixelBufferGetBytesPerRowOfPlane(pb, 0)
    var out = [Int32](repeating: 0, count: gridW * gridH)
    for gy in 0..<gridH {
        let y = (gy * 2 + 1) * h / (gridH * 2)
        let line = (base + y * row).assumingMemoryBound(to: UInt16.self)
        for gx in 0..<gridW {
            let x = (gx * 2 + 1) * w / (gridW * 2)
            // Sixteen neighbours, so a frame's fine detail still counts.
            var sum: Int32 = 0
            for i in 0..<16 { sum += Int32(line[min(x + i, w - 1)] >> 6) }
            out[gy * gridW + gx] = sum / 16
        }
    }
    return out
}

func difference(_ a: [Int32], _ b: [Int32]) -> Double {
    var total = 0
    for i in 0..<a.count { total += abs(Int(a[i] - b[i])) }
    return Double(total) / Double(a.count)
}

struct Seen { let time: Double; let elapsedMs: Int; let g: [Int32] }

/// Plays from `from` for `seconds`, keeping every frame it gets hold of. `cold` starts with the seek,
/// before any playback, as opening a film at a resume point does. Otherwise it plays from the start
/// until a frame shows, and jumps from there, as a viewer does.
@MainActor
func play(_ url: URL, from: Double, seconds: Double, cold: Bool = false) async -> (status: String, seekMs: Int, firstMs: Int, frames: [Seen], stalls: Int, error: String) {
    let item = AVPlayerItem(url: url)
    item.preferredForwardBufferDuration = 2
    let output = AVPlayerItemVideoOutput(pixelBufferAttributes: [
        kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange,
    ])
    item.add(output)
    let player = AVPlayer(playerItem: item)
    player.isMuted = true
    var waited = 0
    while item.status == .unknown && waited < 2000 {
        try? await Task.sleep(for: .milliseconds(10))
        waited += 1
    }
    guard item.status == .readyToPlay else {
        let e = item.error.map { "\(($0 as NSError).domain) \(($0 as NSError).code) \($0.localizedDescription)" } ?? "not ready"
        return ("failed", -1, -1, [], 0, e)
    }
    if !cold {
        player.play()
        let opened = Date()
        while Date().timeIntervalSince(opened) < 15 {
            let now = item.currentTime()
            if output.hasNewPixelBuffer(forItemTime: now), output.copyPixelBuffer(forItemTime: now, itemTimeForDisplay: nil) != nil, now.seconds > 0.2 { break }
            try? await Task.sleep(for: .milliseconds(5))
        }
    }
    let t0 = Date()
    let target = CMTime(seconds: from, preferredTimescale: 90000)
    var seekMs = -1
    player.seek(to: target, toleranceBefore: .zero, toleranceAfter: .zero) { _ in
        seekMs = Int(Date().timeIntervalSince(t0) * 1000)
    }
    if cold {
        player.play()
    }
    var frames: [Seen] = []
    var firstMs = -1
    let limit = seconds + 12
    while Date().timeIntervalSince(t0) < limit {
        if item.status == .failed { break }
        let now = item.currentTime()
        if output.hasNewPixelBuffer(forItemTime: now) {
            var shown = CMTime.invalid
            if let pb = output.copyPixelBuffer(forItemTime: now, itemTimeForDisplay: &shown) {
                let t = shown.isValid ? shown.seconds : now.seconds
                let ms = Int(Date().timeIntervalSince(t0) * 1000)
                if firstMs < 0, t > from - 1 { firstMs = ms }
                // By the frame's own time, not the seek's callback: the target frame can arrive before the callback.
                if t > from - 1 { frames.append(Seen(time: t, elapsedMs: ms, g: grid(pb))) }
            }
        }
        if seekMs >= 0, now.seconds >= from + seconds { break }
        try? await Task.sleep(for: .milliseconds(3))
    }
    let status = item.status == .readyToPlay ? "readyToPlay" : item.status == .failed ? "failed" : "unknown"
    if frames.isEmpty {
        print("no frames: at \(item.currentTime().seconds), control \(player.timeControlStatus.rawValue), waiting \(player.reasonForWaitingToPlay?.rawValue ?? "-"), loaded \(item.loadedTimeRanges.map { $0.timeRangeValue.start.seconds...($0.timeRangeValue.start.seconds + $0.timeRangeValue.duration.seconds) })")
    }
    var error = ""
    if let e = item.error { error = "\((e as NSError).domain) \((e as NSError).code) \(e.localizedDescription)" }
    if let log = item.errorLog() {
        for ev in log.events.prefix(4) { error += " | log \(ev.errorStatusCode) \(ev.errorComment ?? "")" }
    }
    let stalls = item.accessLog()?.events.reduce(0) { $0 + $1.numberOfStalls } ?? -1
    player.pause()
    player.replaceCurrentItem(with: nil)
    return (status, seekMs, firstMs, frames, stalls, error)
}

@MainActor
func jump(_ url: URL, label: String, at: Double, frame: Double) async -> [String: Any] {
    var r: [String: Any] = ["label": label, "target": at]
    // Continuous playing from a whole segment or two back: every frame near the target has its past.
    // After the jump, so the jump finds nothing already made.
    let jumped = await play(url, from: at, seconds: 7)
    let reference = await play(url, from: max(0, at - 9), seconds: 13)
    r["referenceFrames"] = reference.frames.count
    r["referenceStatus"] = reference.status
    let opened = await play(url, from: at, seconds: 3, cold: true)
    r["coldStatus"] = opened.status
    r["coldFirstFrameMs"] = opened.firstMs
    r["coldFrames"] = opened.frames.count
    r["status"] = jumped.status
    r["seekMs"] = jumped.seekMs
    r["firstFrameMs"] = jumped.firstMs
    r["frames"] = jumped.frames.count
    r["stalls"] = jumped.stalls
    if !jumped.error.isEmpty { r["error"] = jumped.error }
    func nearest(_ t: Double) -> (Seen, Double)? {
        var best: (Seen, Double)?
        for f in reference.frames {
            let d = abs(f.time - t)
            if best == nil || d < best!.1 { best = (f, d) }
        }
        return best
    }
    var rows: [[String: Any]] = []
    var worst = 0.0, compared = 0, differing = 0
    for (i, f) in jumped.frames.enumerated() {
        guard let (m, gap) = nearest(f.time), gap < frame / 3 else { continue }
        let d = difference(f.g, m.g)
        compared += 1
        worst = max(worst, d)
        if d > 0.05 { differing += 1 }
        if i < 12 { rows.append(["time": f.time, "ms": f.elapsedMs, "diff": (d * 100).rounded() / 100]) }
    }
    r["first"] = rows
    r["comparedToContinuous"] = compared
    r["framesDiffering"] = differing
    r["worstDiff"] = (worst * 100).rounded() / 100
    if let first = jumped.frames.first {
        r["landedAt"] = first.time
        r["landedFramesFromTarget"] = ((first.time - at) / frame * 100).rounded() / 100
        r["framesBeforeTarget"] = jumped.frames.filter { $0.time < at - frame / 3 }.count
    }
    // If they differ, by how many frames the two have slipped: the shift that makes them match.
    func bestShift(_ a: [Seen], _ b: [Seen]) -> (Int, Double)? {
        guard let f0 = a.dropFirst(5).first else { return nil }
        var best: (Int, Double)?
        for shift in -72...72 {
            var total = 0.0, count = 0
            for (i, f) in a.dropFirst(5).prefix(12).enumerated() where i % 2 == 0 {
                let t = f.time + Double(shift) * frame
                if let m = b.min(by: { abs($0.time - t) < abs($1.time - t) }), abs(m.time - t) < frame / 3 {
                    total += difference(f.g, m.g)
                    count += 1
                }
            }
            if count >= 4, best == nil || total / Double(count) < best!.1 { best = (shift, total / Double(count)) }
        }
        _ = f0
        return best
    }
    if let (shift, d) = bestShift(jumped.frames, reference.frames) {
        r["shiftFrames"] = shift
        r["shiftDiff"] = (d * 100).rounded() / 100
    }
    let second = await play(url, from: max(0, at - 5), seconds: 8)
    if let (shift, d) = bestShift(jumped.frames, second.frames) {
        r["shiftFrames2"] = shift
        r["shiftDiff2"] = (d * 100).rounded() / 100
    }
    // Control: the same frames against the frame after, to show this comparison can tell frames apart.
    if jumped.frames.count > 10 {
        var total = 0.0, count = 0
        for f in jumped.frames.prefix(24) {
            if let (m, gap) = nearest(f.time + frame), gap < frame / 3 { total += difference(f.g, m.g); count += 1 }
        }
        if count > 0 { r["controlNextFrameDiff"] = (total / Double(count) * 100).rounded() / 100 }
    }
    return r
}

@main
struct Main {
    static func main() async {
        setbuf(stdout, nil)
        let a = CommandLine.arguments
        let url = URL(string: a[2])!
        let frame = Double(a[3])!
        var all: [[String: Any]] = []
        for t in a.dropFirst(4) {
            let parts = t.split(separator: ":").map(String.init)
            let r = await jump(url, label: parts[0], at: Double(parts[1])!, frame: frame)
            print(r.filter { $0.key != "first" })
            all.append(r)
        }
        let data = try! JSONSerialization.data(withJSONObject: all, options: [.prettyPrinted, .sortedKeys])
        try! data.write(to: URL(fileURLWithPath: a[1]))
        print("PROBE-DONE")
        exit(0)
    }
}
