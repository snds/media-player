// Runs the test page in Apple's system WebKit through a WKWebView. A stand-in for Safari, not Safari itself.
import AppKit
import WebKit
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let cfg = WKWebViewConfiguration()
cfg.mediaTypesRequiringUserActionForPlayback = []
let frame = NSRect(x: 0, y: 0, width: 800, height: 600)
let web = WKWebView(frame: frame, configuration: cfg)
let win = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
win.contentView = web
win.orderFrontRegardless()
web.load(URLRequest(url: URL(string: "http://127.0.0.1:8830/?auto=1&label=system-wkwebview")!))
var ticks = 0
Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { _ in
  ticks += 1
  web.evaluateJavaScript("document.getElementById('st').textContent") { r, e in print(ticks, r ?? e ?? "nil"); if (r as? String) == "done" { exit(0) } }
  if ticks > 50 { print("gave up"); exit(2) }
}
app.run()
