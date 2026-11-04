// SRV-008 spike: the Swift side of the iOS and tvOS hello-world. Runs one client session through UniFFI.
import Foundation

@main
struct Main {
    static func main() async {
        setbuf(stdout, nil)
        let a = CommandLine.arguments
        guard a.count >= 3, let ticket = try? String(contentsOfFile: a[1], encoding: .utf8) else {
            print("usage: hello <ticket-file> <opts-json>"); exit(2)
        }
        do {
            print(try await runClient(ticket: ticket.trimmingCharacters(in: .whitespacesAndNewlines), optsJson: a[2]))
            print("HELLO-DONE")
        } catch {
            print("{\"failed\":\"\(error)\"}")
        }
        exit(0)
    }
}
