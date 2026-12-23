// The Mac app's window. It starts the part that runs the engine (standalone.mjs)
// and shows the page that this serves; everything else happens there.

import AppKit
import WebKit

let room = NSColor(srgbRed: 0x1f / 255, green: 0x2e / 255, blue: 0x2a / 255, alpha: 1)

final class App: NSObject, NSApplicationDelegate, WKNavigationDelegate, WKUIDelegate {
    private let server = Process()
    /// While this is open the server runs. It closes even if the app crashes.
    private let hold = Pipe()
    private var window: NSWindow!
    private var page: WKWebView!
    private var address: URL?
    private var quitting = false

    func applicationDidFinishLaunching(_: Notification) {
        let settings = WKWebViewConfiguration()
        settings.preferences.isElementFullscreenEnabled = true
        page = WKWebView(frame: .zero, configuration: settings)
        page.navigationDelegate = self
        page.uiDelegate = self
        page.underPageBackgroundColor = room
        page.setValue(false, forKey: "drawsBackground") // No white flash before the page is there.

        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1360, height: 850),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered, defer: false)
        window.title = "Terrarium"
        window.titlebarAppearsTransparent = true
        window.appearance = NSAppearance(named: .darkAqua)
        window.backgroundColor = room
        window.minSize = NSSize(width: 520, height: 420)
        window.isReleasedWhenClosed = false
        window.contentView = page
        window.center()
        window.setFrameAutosaveName("Terrarium")
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        startServer()
    }

    private func startServer() {
        let resources = Bundle.main.resourceURL!
        let out = Pipe()
        server.executableURL = resources.appendingPathComponent("bin/node")
        server.arguments = ["app/standalone.mjs", "bin/terrarium-engine", "."]
        server.currentDirectoryURL = resources
        server.standardInput = hold
        server.standardOutput = out
        out.fileHandleForReading.readabilityHandler = { [weak self] handle in
            let text = String(decoding: handle.availableData, as: UTF8.self)
            if text.isEmpty { handle.readabilityHandler = nil }
            guard let place = text.range(of: #"http://localhost:\d+"#, options: .regularExpression) else { return }
            DispatchQueue.main.async { self?.open(URL(string: String(text[place]))!) }
        }
        server.terminationHandler = { [weak self] _ in
            DispatchQueue.main.async { self?.stopped() }
        }
        do { try server.run() } catch { stopped() }
    }

    private func open(_ url: URL) {
        guard address == nil else { return }
        address = url
        page.load(URLRequest(url: url))
    }

    private func stopped() {
        if quitting { return }
        let alert = NSAlert()
        alert.messageText = "Terrarium has stopped"
        alert.informativeText = "Your wallpapers are safe. Open the app again to go on."
        alert.addButton(withTitle: "Quit")
        alert.runModal()
        NSApp.terminate(nil)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool { true }

    func applicationWillTerminate(_: Notification) {
        quitting = true
        try? hold.fileHandleForWriting.close()
        if server.isRunning { server.waitUntilExit() }
    }

    /// The window shows the app's own page and nothing else.
    func webView(_: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        let url = action.request.url
        return url?.host == address?.host && url?.port == address?.port ? .allow : .cancel
    }

    func webViewWebContentProcessDidTerminate(_ view: WKWebView) { view.reload() }
}

func menu() -> NSMenu {
    func item(_ title: String, _ action: Selector, _ key: String, _ keys: NSEvent.ModifierFlags = .command) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: action, keyEquivalent: key)
        item.keyEquivalentModifierMask = keys
        return item
    }
    func part(_ title: String, _ items: [NSMenuItem]) -> NSMenuItem {
        let part = NSMenuItem()
        part.submenu = NSMenu(title: title)
        items.forEach { part.submenu!.addItem($0) }
        return part
    }
    let menu = NSMenu()
    menu.addItem(part("Terrarium", [
        item("About Terrarium", #selector(NSApplication.orderFrontStandardAboutPanel(_:)), ""),
        .separator(),
        item("Hide Terrarium", #selector(NSApplication.hide(_:)), "h"),
        .separator(),
        item("Quit Terrarium", #selector(NSApplication.terminate(_:)), "q"),
    ]))
    // Without these, copying and pasting doesn't work in the text box.
    menu.addItem(part("Edit", [
        item("Undo", Selector(("undo:")), "z"),
        item("Redo", Selector(("redo:")), "z", [.command, .shift]),
        .separator(),
        item("Cut", #selector(NSText.cut(_:)), "x"),
        item("Copy", #selector(NSText.copy(_:)), "c"),
        item("Paste", #selector(NSText.paste(_:)), "v"),
        item("Select All", #selector(NSText.selectAll(_:)), "a"),
    ]))
    menu.addItem(part("Window", [
        item("Minimise", #selector(NSWindow.performMiniaturize(_:)), "m"),
        item("Close", #selector(NSWindow.performClose(_:)), "w"),
        item("Full Screen", #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control]),
    ]))
    return menu
}

let app = NSApplication.shared
let delegate = App()
app.delegate = delegate
app.mainMenu = menu()
app.setActivationPolicy(.regular)
app.run()
