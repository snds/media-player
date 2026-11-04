// APL-135 spike, throwaway. Runs AVPlayer and URLSession against plain HTTP, self-signed and
// local-CA HTTPS, directly and through three delegate workarounds. Prints one JSON line per case.
import AVFoundation
import CryptoKit
import Foundation
import Network

let env = ProcessInfo.processInfo.environment
let ip = env["PROBE_IP"]!, localName = env["PROBE_NAME"]!
let pinSelf = env["PIN_SELF"]!, pinLeaf = env["PIN_LEAF"]!
let pinWrong = String(repeating: "0", count: 64)
let path = "/hls/master.m3u8"
let reachTarget = 3.0
let caseLimit: TimeInterval = 15

func emit(_ d: [String: Any]) {
    let data = try! JSONSerialization.data(withJSONObject: d, options: [.sortedKeys])
    print(String(data: data, encoding: .utf8)!)
    fflush(stdout)
}

func describe(_ e: Error?) -> String {
    guard let e = e as NSError? else { return "" }
    var s = "\(e.domain) \(e.code)"
    if let u = e.userInfo[NSUnderlyingErrorKey] as? NSError {
        s += " < \(u.domain) \(u.code)"
        if let u2 = u.userInfo[NSUnderlyingErrorKey] as? NSError { s += " < \(u2.domain) \(u2.code)" }
    }
    return s
}

final class Pin: NSObject, URLSessionDelegate, URLSessionTaskDelegate, @unchecked Sendable {
    let pin: String?
    var challenges = 0
    init(_ pin: String?) { self.pin = pin }
    static func hash(_ t: SecTrust) -> String {
        guard let chain = SecTrustCopyCertificateChain(t) as? [SecCertificate], let leaf = chain.first else { return "" }
        return SHA256.hash(data: SecCertificateCopyData(leaf) as Data).map { String(format: "%02x", $0) }.joined()
    }
    func urlSession(_ s: URLSession, didReceive c: URLAuthenticationChallenge,
                    completionHandler h: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        guard c.protectionSpace.authenticationMethod == NSURLAuthenticationMethodServerTrust,
              let t = c.protectionSpace.serverTrust, let pin else {
            h(.performDefaultHandling, nil); return
        }
        challenges += 1
        if Pin.hash(t) == pin { h(.useCredential, URLCredential(trust: t)) } else { h(.cancelAuthenticationChallenge, nil) }
    }
    func session() -> URLSession {
        let cfg = URLSessionConfiguration.ephemeral
        return URLSession(configuration: cfg, delegate: self, delegateQueue: nil)
    }
}

/// Plain resource-loader delegate on an https URL: only answers authentication challenges.
final class ChallengeLoader: NSObject, AVAssetResourceLoaderDelegate, @unchecked Sendable {
    let pin: String; var challenges = 0, methods = Set<String>(), loads = 0
    init(_ pin: String) { self.pin = pin }
    func resourceLoader(_ r: AVAssetResourceLoader, shouldWaitForLoadingOfRequestedResource q: AVAssetResourceLoadingRequest) -> Bool {
        loads += 1; return false
    }
    func resourceLoader(_ r: AVAssetResourceLoader, shouldWaitForResponseTo c: URLAuthenticationChallenge) -> Bool {
        challenges += 1; methods.insert(c.protectionSpace.authenticationMethod)
        guard let t = c.protectionSpace.serverTrust, Pin.hash(t) == pin else { return false }
        c.sender?.use(URLCredential(trust: t), for: c)
        return true
    }
}

/// Custom URL scheme: AVFoundation asks us for every resource and we fetch it with a pinned URLSession.
final class SchemeLoader: NSObject, AVAssetResourceLoaderDelegate, @unchecked Sendable {
    enum Mode { case serveAll, redirectSegments }
    let session: URLSession, mode: Mode
    var served = 0, redirected = 0, lastErr = ""
    init(_ s: URLSession, _ m: Mode) { session = s; mode = m }
    func resourceLoader(_ r: AVAssetResourceLoader, shouldWaitForLoadingOfRequestedResource q: AVAssetResourceLoadingRequest) -> Bool {
        guard let u = q.request.url, var c = URLComponents(url: u, resolvingAgainstBaseURL: false) else { return false }
        c.scheme = "https"
        let real = c.url!
        if mode == .redirectSegments, real.pathExtension != "m3u8" {
            var red = URLRequest(url: real)
            red.httpMethod = "GET"
            q.redirect = red
            q.response = HTTPURLResponse(url: u, statusCode: 302, httpVersion: nil, headerFields: ["Location": real.absoluteString])
            redirected += 1
            q.finishLoading()
            return true
        }
        var req = URLRequest(url: real)
        if let d = q.dataRequest, !d.requestsAllDataToEndOfResource {
            req.setValue("bytes=\(d.requestedOffset)-\(d.requestedOffset + Int64(d.requestedLength) - 1)", forHTTPHeaderField: "Range")
        }
        let t = session.dataTask(with: req) { data, resp, err in
            guard let data, let http = resp as? HTTPURLResponse, err == nil else {
                self.lastErr = describe(err); q.finishLoading(with: err ?? URLError(.badServerResponse)); return
            }
            if let ci = q.contentInformationRequest {
                let ext = real.pathExtension
                ci.contentType = ext == "m3u8" ? "public.m3u-playlist" : "public.mpeg-4"
                ci.contentLength = Int64(data.count)
                ci.isByteRangeAccessSupported = http.statusCode == 206
            }
            q.dataRequest?.respond(with: data)
            self.served += 1
            q.finishLoading()
        }
        t.resume()
        return true
    }
}

/// Loopback HTTP server inside the app. AVPlayer sees http://127.0.0.1; the bytes come through a pinned URLSession.
final class LoopbackProxy: @unchecked Sendable {
    let upstream: String, session: URLSession
    let listener: NWListener
    var requests = 0
    init(upstream: String, session: URLSession) throws {
        self.upstream = upstream; self.session = session
        let p = NWParameters.tcp
        p.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
        listener = try NWListener(using: p)
    }
    func start() async -> UInt16 {
        await withCheckedContinuation { (k: CheckedContinuation<UInt16, Never>) in
            var done = false
            listener.stateUpdateHandler = { s in
                if case .ready = s, !done { done = true; k.resume(returning: self.listener.port!.rawValue) }
                if case .failed = s, !done { done = true; k.resume(returning: 0) }
            }
            listener.newConnectionHandler = { c in c.start(queue: .global()); self.readHead(c, Data()) }
            listener.start(queue: .global())
        }
    }
    func readHead(_ c: NWConnection, _ soFar: Data) {
        c.receive(minimumIncompleteLength: 1, maximumLength: 16384) { d, _, eof, err in
            var buf = soFar; if let d { buf.append(d) }
            if let r = buf.range(of: Data("\r\n\r\n".utf8)) {
                self.handle(c, String(decoding: buf[..<r.lowerBound], as: UTF8.self))
            } else if !eof && err == nil { self.readHead(c, buf) } else { c.cancel() }
        }
    }
    func handle(_ c: NWConnection, _ head: String) {
        let lines = head.components(separatedBy: "\r\n")
        let parts = lines[0].split(separator: " ")
        guard parts.count >= 2 else { c.cancel(); return }
        requests += 1
        var req = URLRequest(url: URL(string: upstream + parts[1])!)
        req.httpMethod = String(parts[0])
        for l in lines.dropFirst() where l.lowercased().hasPrefix("range:") {
            req.setValue(String(l.dropFirst(6)).trimmingCharacters(in: .whitespaces), forHTTPHeaderField: "Range")
        }
        session.dataTask(with: req) { data, resp, err in
            guard let http = resp as? HTTPURLResponse, err == nil else {
                c.send(content: Data("HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".utf8), completion: .contentProcessed { _ in c.cancel() })
                return
            }
            let body = data ?? Data()
            var h = "HTTP/1.1 \(http.statusCode) X\r\nContent-Length: \(http.value(forHTTPHeaderField: "Content-Length") ?? String(body.count))\r\nConnection: close\r\n"
            for k in ["Content-Type", "Content-Range", "Accept-Ranges"] {
                if let v = http.value(forHTTPHeaderField: k) { h += "\(k): \(v)\r\n" }
            }
            h += "\r\n"
            var out = Data(h.utf8)
            if req.httpMethod != "HEAD" { out.append(body) }
            c.send(content: out, completion: .contentProcessed { _ in c.cancel() })
        }.resume()
    }
}

@MainActor
func play(_ item: AVPlayerItem) async -> (ok: Bool, frameMs: Int?, reached: Double, err: String, log: String) {
    let output = AVPlayerItemVideoOutput(pixelBufferAttributes: nil)
    item.add(output)
    let player = AVPlayer(playerItem: item)
    player.isMuted = true
    player.play()
    let start = Date()
    var frameMs: Int?
    while Date().timeIntervalSince(start) < caseLimit {
        if item.status == .failed { break }
        if player.currentTime().seconds >= reachTarget, frameMs != nil { break }
        if output.hasNewPixelBuffer(forItemTime: item.currentTime()) {
            _ = output.copyPixelBuffer(forItemTime: item.currentTime(), itemTimeForDisplay: nil)
            if frameMs == nil { frameMs = Int(Date().timeIntervalSince(start) * 1000) }
        }
        try? await Task.sleep(for: .milliseconds(20))
    }
    let reached = player.currentTime().seconds
    let ok = frameMs != nil && reached >= reachTarget
    let log = item.errorLog()?.events.prefix(2).map { "\($0.errorStatusCode) \($0.errorDomain) \($0.errorComment ?? "")" }.joined(separator: " ; ") ?? ""
    let err = describe(item.error)
    player.pause(); player.replaceCurrentItem(with: nil)
    return (ok, frameMs, reached.isNaN ? 0 : reached, err, log)
}

func report(_ name: String, _ r: (ok: Bool, frameMs: Int?, reached: Double, err: String, log: String), _ extra: [String: Any] = [:]) {
    var d: [String: Any] = ["case": name, "ok": r.ok, "reached": (r.reached * 10).rounded() / 10, "err": r.err, "log": r.log]
    d["first_frame_ms"] = r.frameMs ?? -1
    for (k, v) in extra { d[k] = v }
    emit(d)
}

func urlSessionCase(_ name: String, _ url: String, pin: String?) async {
    let p = Pin(pin)
    let t = Date()
    do {
        let (d, resp) = try await p.session().data(from: URL(string: url)!)
        emit(["case": name, "ok": (resp as? HTTPURLResponse)?.statusCode == 200, "bytes": d.count, "ms": Int(Date().timeIntervalSince(t) * 1000), "challenges": p.challenges, "err": ""])
    } catch {
        emit(["case": name, "ok": false, "ms": Int(Date().timeIntervalSince(t) * 1000), "challenges": p.challenges, "err": describe(error)])
    }
}

@MainActor
func runAll() async {
    let plistKeys = (Bundle.main.object(forInfoDictionaryKey: "NSAppTransportSecurity") as? [String: Any])?.keys.sorted() ?? []
    #if targetEnvironment(simulator)
    let sim = true
    #else
    let sim = false
    #endif
    emit(["case": "env", "ok": true, "bundle": Bundle.main.bundleIdentifier ?? "none", "ats": plistKeys, "simulator": sim, "label": env["PROBE_LABEL"] ?? ""])

    // 1. AVPlayer with nothing special. Direct first, so no workaround can warm up a session.
    for (host, tag) in [(ip, "ip"), (localName, "name")] {
        report("avplayer-plain-http-\(tag)", await play(AVPlayerItem(url: URL(string: "http://\(host):8840\(path)")!)))
        report("avplayer-self-signed-\(tag)", await play(AVPlayerItem(url: URL(string: "https://\(host):8841\(path)")!)))
        report("avplayer-local-ca-\(tag)", await play(AVPlayerItem(url: URL(string: "https://\(host):8842\(path)")!)))
    }
    // 2. URLSession controls.
    await urlSessionCase("urlsession-self-signed-default", "https://\(ip):8841\(path)", pin: nil)
    await urlSessionCase("urlsession-local-ca-default", "https://\(ip):8842\(path)", pin: nil)
    await urlSessionCase("urlsession-self-signed-pinned", "https://\(ip):8841\(path)", pin: pinSelf)
    await urlSessionCase("urlsession-self-signed-pinned-name", "https://\(localName):8841\(path)", pin: pinSelf)
    await urlSessionCase("urlsession-self-signed-wrong-pin", "https://\(ip):8841\(path)", pin: pinWrong)
    await urlSessionCase("urlsession-local-ca-pinned", "https://\(ip):8842\(path)", pin: pinLeaf)

    // Control: does App Transport Security apply to this process at all? Plain HTTP to a public name.
    await urlSessionCase("urlsession-ats-control-public-http", "http://example.com/", pin: nil)

    // 3. Workaround A: answer the auth challenge from a resource-loader delegate on the https URL.
    do {
        let asset = AVURLAsset(url: URL(string: "https://\(ip):8841\(path)")!)
        let l = ChallengeLoader(pinSelf)
        asset.resourceLoader.setDelegate(l, queue: .global())
        report("loader-challenge-self-signed", await play(AVPlayerItem(asset: asset)), ["challenges": l.challenges, "methods": Array(l.methods), "loads": l.loads])
    }
    // 4. Workaround B: custom scheme, every byte through a pinned URLSession.
    for (name, pin) in [("loader-scheme-all-self-signed", pinSelf), ("loader-scheme-all-wrong-pin", pinWrong)] {
        let p = Pin(pin)
        let l = SchemeLoader(p.session(), .serveAll)
        let asset = AVURLAsset(url: URL(string: "spikes://\(ip):8841\(path)")!)
        asset.resourceLoader.setDelegate(l, queue: .global())
        report(name, await play(AVPlayerItem(asset: asset)), ["served": l.served, "pin_challenges": p.challenges, "loader_err": l.lastErr])
    }
    // 5. Workaround C: playlists through the loader, segments redirected to the real https URL.
    do {
        let p = Pin(pinSelf)
        let l = SchemeLoader(p.session(), .redirectSegments)
        let asset = AVURLAsset(url: URL(string: "spikes://\(ip):8841\(path)")!)
        asset.resourceLoader.setDelegate(l, queue: .global())
        report("loader-scheme-redirect-self-signed", await play(AVPlayerItem(asset: asset)), ["served": l.served, "redirected": l.redirected, "loader_err": l.lastErr])
    }
    // 6. Workaround D: loopback proxy inside the app, pinned URLSession upstream.
    for (name, pin) in [("loopback-proxy-self-signed", pinSelf), ("loopback-proxy-wrong-pin", pinWrong)] {
        let p = Pin(pin)
        do {
            let proxy = try LoopbackProxy(upstream: "https://\(ip):8841", session: p.session())
            let port = await proxy.start()
            report(name, await play(AVPlayerItem(url: URL(string: "http://127.0.0.1:\(port)\(path)")!)), ["requests": proxy.requests, "pin_challenges": p.challenges])
            proxy.listener.cancel()
        } catch { emit(["case": name, "ok": false, "err": describe(error)]) }
    }
    print("PROBE-DONE")
    fflush(stdout)
    exit(0)
}
