// Minimal macOS host. The editor opens in the user's usual browser.
import AppKit

final class Launcher: NSObject, NSApplicationDelegate {
    private let server = Process()
    private var quitting = false

    func applicationDidFinishLaunching(_ notification: Notification) {
        let menu = NSMenu()
        let item = NSMenuItem()
        menu.addItem(item)
        let appMenu = NSMenu()
        appMenu.addItem(withTitle: "打开微光排印", action: #selector(showPaper), keyEquivalent: "o").target = self
        appMenu.addItem(withTitle: "退出微光排印", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        item.submenu = appMenu
        NSApp.mainMenu = menu
        server.executableURL = Bundle.main.executableURL!.deletingLastPathComponent().appendingPathComponent("matchtex-server")
        server.arguments = Array(CommandLine.arguments.dropFirst().filter { $0 == "--no-browser" })
        server.terminationHandler = { [weak self] _ in
            DispatchQueue.main.async { self?.stopped() }
        }
        do { try server.run() } catch { stopped() }
    }

    @objc func showPaper() {
        NSWorkspace.shared.open(URL(string: "http://127.0.0.1:8090")!)
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if server.isRunning { showPaper() }
        return true
    }

    func applicationWillTerminate(_ notification: Notification) {
        quitting = true
        if server.isRunning { server.terminate() }
    }

    private func stopped() {
        if quitting { return }
        if server.arguments?.contains("--no-browser") != true {
            let alert = NSAlert()
            alert.messageText = "微光排印未能保持运行"
            alert.informativeText = "请检查本机 8090 端口是否已占用，以及应用是否完整解压。"
            alert.runModal()
        }
        NSApp.terminate(nil)
    }
}

let app = NSApplication.shared
let delegate = Launcher()
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
