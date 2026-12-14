// Rust Data Search Watcher: the icon in the menu bar. It reads the engine's file of progress every few seconds,
// asks Core.swift what to show, and shows it: a gold icon that fills while long work lasts, one line under the
// pointer, the bars on a click, and a notification when long work is done or has been stuck for an hour. Since 0.2.1
// the icon is always in the menu bar, an empty outline when there is no long
// work, and its menu can hide it until long work begins; opening the watcher again brings it back.
//
// It only reads. It reads one file, progress.json in the engine's folder, and asks the system whether the
// process named in it is still running. It writes nothing, opens no connection of any kind, and never controls
// the engine. Built with Apple's own tools, with no library from outside.
//
// One exception, on the user's click only (since 0.1.2): the line "Open at login" in its menu asks macOS to
// open the watcher itself when the user logs in, or no longer to. That is
// SMAppService.mainApp, in openAtLoginClicked and nowhere else; the watcher never does it on its own.
import AppKit
import ServiceManagement
import UserNotifications

final class Watcher: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private var item: NSStatusItem?
    private var memory = Memory()
    private var last = Look()
    /// The user's click on "Hide until there is long work", until long work begins. Kept only while the watcher
    /// runs: nothing is written to remember it.
    private var hidden = false
    private var lastBar = Bar()
    /// Whether the menu bar was dark when the icon was last drawn: the icon is drawn again when that changes.
    private var lastDark: Bool?
    private var timer: Timer?
    private let file: URL
    /// The line "Open at login" of the menu, and the line under it that says what stands in the way, if anything.
    private var loginLine: NSMenuItem?
    private var loginNote: NSMenuItem?
    /// Why the user's last click on "Open at login" did not go through, until the next click.
    private var loginFailure: String?

    override init() {
        // The engine's folder: RustDataSearch in the home folder, unless the engine is set to another one. The
        // watcher is told so by an argument when the engine's folder is elsewhere.
        let args = CommandLine.arguments
        if let i = args.firstIndex(of: "--engine-folder"), i + 1 < args.count {
            file = URL(fileURLWithPath: args[i + 1]).appendingPathComponent("progress.json")
        } else {
            file = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("RustDataSearch").appendingPathComponent("progress.json")
        }
        super.init()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.accessory)  // no window and no place in the Dock: the menu bar only
        look()
        timer = Timer.scheduledTimer(withTimeInterval: 5, repeats: true) { [weak self] _ in self?.look() }
    }

    /// Opened again while it runs: a hidden icon comes back at once.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        reopened(hidden: &hidden)
        lastBar = bar(last, hidden: &hidden)
        show(last, lastBar)
        return false
    }

    /// Whether the process that last wrote the file is still a copy of the engine.
    private func engineRunning(_ pid: Int32) -> Bool {
        guard pid > 0, kill(pid, 0) == 0 || errno == EPERM else { return false }
        var name = [CChar](repeating: 0, count: 256)
        guard proc_name(pid, &name, UInt32(name.count)) > 0 else { return false }
        return String(cString: name) == "rust-data-search"
    }

    private func look() {
        let progress = (try? Data(contentsOf: file)).flatMap(readProgress)
        let now = Int64(Date().timeIntervalSince1970 * 1000)
        let next = decide(progress, nowMs: now, engineRunning: progress.map { engineRunning($0.process) } ?? false, memory: &memory)
        for notice in next.notices {
            send(notice)
        }
        let nextBar = bar(next, hidden: &hidden)
        let dark = item?.button.map { $0.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua }
        if next != last || nextBar != lastBar || dark != lastDark {
            show(next, nextBar)
            last = next
            lastBar = nextBar
            lastDark = item?.button.map { $0.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua }
        }
    }

    /// The user's click on "Hide until there is long work": the icon goes until long work begins.
    @objc private func hideClicked(_ sender: NSMenuItem) {
        hidden = true
        lastBar = bar(last, hidden: &hidden)
        show(last, lastBar)
    }

    private func show(_ look: Look, _ bar: Bar) {
        guard bar.visible else {
            if let item = item {
                NSStatusBar.system.removeStatusItem(item)
                self.item = nil
            }
            return
        }
        if item == nil {
            item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        }
        guard let item = item, let button = item.button else { return }
        // Without long work the outline stays empty, whatever was last shown.
        button.image = Icon.make(fill: look.shown ? look.fill : 0, paused: look.shown && !look.pause.isEmpty, dark: button.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua)
        button.toolTip = bar.tooltip
        let menu = NSMenu()
        let font = NSFont.monospacedSystemFont(ofSize: 12, weight: .regular)
        for line in look.lines {
            let entry = NSMenuItem(title: line, action: nil, keyEquivalent: "")
            entry.attributedTitle = Icon.goldBlocks(line, font: font)
            entry.isEnabled = false
            menu.addItem(entry)
        }
        if look.lines.isEmpty {
            let entry = NSMenuItem(title: bar.tooltip, action: nil, keyEquivalent: "")
            entry.isEnabled = false
            menu.addItem(entry)
        }
        if !look.pause.isEmpty {
            menu.addItem(.separator())
            let entry = NSMenuItem(title: look.pause, action: nil, keyEquivalent: "")
            entry.isEnabled = false
            menu.addItem(entry)
        }
        menu.addItem(.separator())
        if bar.offerHide {
            let hide = NSMenuItem(title: hideLine, action: #selector(hideClicked(_:)), keyEquivalent: "")
            hide.target = self
            menu.addItem(hide)
        }
        let login = NSMenuItem(title: "Open at login", action: #selector(openAtLoginClicked(_:)), keyEquivalent: "")
        login.target = self
        menu.addItem(login)
        let note = NSMenuItem(title: "", action: nil, keyEquivalent: "")
        note.isEnabled = false
        menu.addItem(note)
        loginLine = login
        loginNote = note
        showLogin()
        menu.delegate = self
        let about = NSMenuItem(title: "Rust Data Search Watcher \(watcherVersion): it only reads the engine's progress", action: nil, keyEquivalent: "")
        about.isEnabled = false
        menu.addItem(about)
        menu.addItem(NSMenuItem(title: "Quit the watcher", action: #selector(NSApplication.terminate(_:)), keyEquivalent: ""))
        item.menu = menu
    }

    /// The tick of "Open at login" is read from macOS each time the menu opens, so that a change made in System
    /// Settings shows too.
    func menuNeedsUpdate(_ menu: NSMenu) {
        showLogin()
    }

    /// Whether the watcher runs from Applications: the Mac's own, or the one in the home folder.
    private var inApplications: Bool {
        let folder = Bundle.main.bundleURL.deletingLastPathComponent().standardizedFileURL.path
        let home = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications").standardizedFileURL.path
        return folder == "/Applications" || folder == home
    }

    private func showLogin() {
        guard let login = loginLine, let note = loginNote else { return }
        let status = SMAppService.mainApp.status
        login.state = status == .enabled ? .on : (status == .requiresApproval ? .mixed : .off)
        var text = ""
        if let failure = loginFailure {
            text = failure
        } else if status == .requiresApproval {
            text = "macOS waits for your approval: System Settings, General, Login Items"
        } else if status != .enabled && !inApplications {
            text = "To use this, first move the watcher into Applications and open it from there"
        }
        note.title = text
        note.isHidden = text.isEmpty
    }

    /// The user's click on "Open at login": on when it was off, off when it was on or waiting for approval.
    /// The one place where the watcher asks macOS to open a program, and that program is the watcher itself.
    @objc private func openAtLoginClicked(_ sender: NSMenuItem) {
        let service = SMAppService.mainApp
        loginFailure = nil
        if service.status == .enabled || service.status == .requiresApproval {
            do {
                try service.unregister()
            } catch {
                loginFailure = "Not turned off: \(error.localizedDescription)"
            }
        } else if inApplications {
            do {
                try service.register()
            } catch {
                // When macOS wants the user's approval first it says so by an error as well: the line under
                // "Open at login" then says where to give it, and that is no failure.
                if service.status != .requiresApproval {
                    loginFailure = "Not turned on: \(error.localizedDescription)"
                }
            }
        }
        showLogin()
    }

    /// One notification, without sound. macOS asks the user once whether to allow them, and holds them back
    /// during Focus by itself.
    private func send(_ text: String) {
        let centre = UNUserNotificationCenter.current()
        centre.requestAuthorization(options: [.alert]) { granted, _ in
            guard granted else { return }
            let content = UNMutableNotificationContent()
            content.title = "Rust Data Search"
            content.body = text
            content.sound = nil
            centre.add(UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: nil))
        }
    }
}

@main
struct Main {
    static func main() {
        let app = NSApplication.shared
        let watcher = Watcher()
        app.delegate = watcher
        app.run()
    }
}
