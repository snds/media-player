// A one-screen SwiftUI app with no Rust, to measure what the core adds.
import SwiftUI

struct BaselineApp: App {
    var body: some Scene { WindowGroup { List { Text("baseline") } } }
}

@main
enum Main {
    static func main() { BaselineApp.main() }
}
