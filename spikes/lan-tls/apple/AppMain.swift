import SwiftUI
@main
struct ProbeApp: App {
    var body: some Scene {
        WindowGroup { Text("APL-135 probe").task { await runAll() } }
    }
}
