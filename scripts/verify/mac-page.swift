// A window with a page of text, for mac-tools.py to type in and cover. It
// tells what it holds and does what it's told over its input and output, so
// no app has to be allowed to control another one.
import AppKit

final class Page: NSObject, NSTextViewDelegate, NSApplicationDelegate {
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
    let text = NSTextView(frame: NSRect(x: 0, y: 0, width: 400, height: 300))

    func applicationDidFinishLaunching(_ note: Notification) {
        window.title = ProcessInfo.processInfo.processName
        window.isReleasedWhenClosed = false
        text.isRichText = false
        text.autoresizingMask = [.width, .height]
        text.font = .systemFont(ofSize: 24)
        text.isAutomaticTextReplacementEnabled = false
        text.isAutomaticSpellingCorrectionEnabled = false
        text.isAutomaticTextCompletionEnabled = false
        window.contentView = text
        window.makeFirstResponder(text)
        window.orderFrontRegardless()
        DispatchQueue.global().async {
            while let line = readLine() {
                let words = line.split(separator: " ", maxSplits: 1).map(String.init)
                DispatchQueue.main.sync { self.obey(words[0], words.count > 1 ? words[1] : "") }
            }
            exit(0)
        }
    }

    func obey(_ what: String, _ rest: String) {
        var answer = "ok"
        switch what {
        case "frame":  // x y w h, from the top left of the screen
            let n = rest.split(separator: " ").compactMap { Double($0) }
            let top = NSScreen.screens[0].frame.height
            window.setFrame(NSRect(x: n[0], y: top - n[1] - n[3], width: n[2], height: n[3]), display: true)
        case "set":
            text.string = rest
            text.setSelectedRange(NSRange(location: (rest as NSString).length, length: 0))
        case "colour":
            text.backgroundColor = rest == "red" ? .systemRed : .systemTeal
        case "get":
            answer = String(data: try! JSONEncoder().encode([text.string]), encoding: .utf8)!
        case "active":
            answer = NSApp.isActive ? "yes" : "no"
        case "close":
            window.close()
        default:
            answer = "?"
        }
        print(answer)
        fflush(stdout)
    }
}

let app = NSApplication.shared
let page = Page()
app.delegate = page
app.setActivationPolicy(.regular)
app.run()
