// Rust Data Search Watcher: the part that decides, without any window. It reads the engine's file of progress
// (progress.json in the engine's folder, version 1 or 2, described at the top of src/progress.rs) and works out what
// the menu bar icon shows. Kept apart from the window part so that it can be checked by itself
// (Checks/main.swift, run by tools/check.sh).
//
// The design (since 0.1.0 of the watcher):
// the icon appears only while there is long work (more than about ten minutes left), fills in gold by the time
// left, shows "Ready about 12:10" or "estimating" when the pointer rests on it, shows the four bars on a click,
// says plainly when work is paused or stopped, and sends one notification when long work is done and one when
// it has been stuck for more than an hour. It only reads; it never controls the engine. Changed in 0.2.1:
// the icon is always in the menu bar, an empty outline when there is no long work, with a
// menu line to hide it until long work begins (bar(), below). decide() still says what the long work is.
import Foundation

let watcherVersion = "0.2.1"

struct ProgressPass: Decodable, Equatable {
    let what: String
    let source: String
    let state: String
    let why: String
    let done: Int64
    let of: Int64
    let unit: String
    let percent: Int64
    let as_of: String
    let started: String?
    let started_ms: Int64?
    let estimating: Bool
    let seconds_left: Int64?
    let expected_end: String?

    /// "Tresorit, words", "Mail, meaning", "Box, words": by the source the file names (until 0.1.3 every source
    /// but Tresorit was called Mail).
    var name: String { sourceName(source) + ", " + what }
    var underWay: Bool { state == "under way" }
}

struct ProgressFile: Decodable, Equatable {
    let v: Int
    let engine: String
    let written: String
    let written_ms: Int64
    let process: Int32
    /// "passed", "did not pass" or "not run yet". Written from 0.1.19 on; missing in a file of 0.1.18.
    let self_check: String?
    let passes: [ProgressPass]
}

/// The name of a source as the menu and the notices write it.
func sourceName(_ source: String) -> String {
    switch source {
    case "tresorit": return "Tresorit"
    case "mail": return "Mail"
    case "box": return "Box"
    default: return source.prefix(1).uppercased() + source.dropFirst()
    }
}

/// Reads the file. nil when it is not there or cannot be read. Version 1 (the engine up to 0.1.19: the four passes
/// of Tresorit and mail) and version 2 (from 0.2.0: a pass by words and one by meaning for each source the engine
/// knows, each naming its source). A file of a later version is not read: the icon then shows nothing.
func readProgress(_ data: Data) -> ProgressFile? {
    guard let file = try? JSONDecoder().decode(ProgressFile.self, from: data) else { return nil }
    switch file.v {
    case 1: guard file.passes.count == 4 else { return nil }
    case 2: guard !file.passes.isEmpty, file.passes.allSatisfy({ !$0.source.isEmpty && !$0.what.isEmpty }) else { return nil }
    default: return nil
    }
    return file
}

/// What the watcher remembers from one look to the next.
struct Memory: Equatable {
    /// The icon is shown: long work is under way.
    var shown = false
    /// When the long work began, and the highest fill shown so far (the gold never goes back down).
    var startedMs: Int64 = 0
    var fill: Double = 0
    /// How long the engine has been at the long work, by the engine's own clock: the time between two files
    /// it wrote while nothing was paused. A pause adds nothing, so the gold stands still while the engine does.
    /// And the moment of the last file counted.
    var activeMs: Int64 = 0
    var lastWrittenMs: Int64 = 0
    /// The passes that were under way while the icon was shown: for the notification at the end.
    var long: Set<String> = []
    /// Since when nothing has moved, and whether the notification about it was sent.
    var stuckSinceMs: Int64 = 0
    var stuckNoticeSent = false
    /// Since when nothing has been under way while the icon is shown: the work is called done only after a
    /// while, since the model may begin right after the words.
    var idleSinceMs: Int64 = 0
}

/// What the icon and its menu show, and the notifications to send now.
struct Look: Equatable {
    var shown = false
    /// 0 to 1: how much of the icon is gold, from the bottom.
    var fill: Double = 0
    /// The line shown when the pointer rests on the icon.
    var tooltip = ""
    /// Paused or stopped: one line why. Empty while all goes well.
    var pause = ""
    /// The four lines of the menu, one for each pass.
    var lines: [String] = []
    var notices: [String] = []
}

/// What the menu bar shows of the watcher, beside what decide() says of the long work.
struct Bar: Equatable {
    /// The icon is in the menu bar.
    var visible = false
    /// The line shown when the pointer rests on the icon.
    var tooltip = ""
    /// The menu offers "Hide until there is long work".
    var offerHide = false
}

/// The menu line that hides the icon until long work begins.
let hideLine = "Hide until there is long work"

/// What the menu bar shows, from what decide() says, and whether the user has chosen to hide the icon (since
/// 0.2.1). The icon is always in the menu bar: filling in gold while there is long work,
/// as decide() says, and an empty outline the rest of the time, with the bars one click away. The menu line
/// "Hide until there is long work" takes it away until long work begins; then it comes back by itself, and the
/// choice is forgotten. The choice lives only while the watcher runs: nothing is written to remember it, so a
/// restart of the watcher or of the Mac brings the icon back. To keep it away for good, macOS has its own switch
/// (System Settings, Menu Bar).
func bar(_ look: Look, hidden: inout Bool) -> Bar {
    if look.shown {
        hidden = false
        return Bar(visible: true, tooltip: look.tooltip, offerHide: false)
    }
    let tooltip = look.lines.isEmpty ? "Rust Data Search: no progress from the engine has been read" : "Rust Data Search: no long work under way"
    return Bar(visible: !hidden, tooltip: tooltip, offerHide: true)
}

/// The watcher opened again while it runs (from Applications, or by Spotlight): a hidden icon comes back at once,
/// so that its menu, and "Quit the watcher" in it, can always be reached without Activity Monitor.
func reopened(hidden: inout Bool) {
    hidden = false
}

/// Ten minutes: shorter work brings no icon.
let longWorkSeconds: Int64 = 600
/// A file older than this, while work is under way, means the engine is not at work. Five minutes: the engine
/// writes the file between two stretches of work, and one stretch can take a few minutes on a busy Mac (a very
/// long text through the model, the first look at a great deal of mail). Until 0.1.1 it was 90 seconds.
let staleMs: Int64 = 300_000
/// Nothing under way for this long: the long work is done.
let doneAfterMs: Int64 = 120_000
/// A file older than this is left by an engine that is no longer there (removed, or not started for a day): the
/// icon goes, without a word.
let forgottenMs: Int64 = 86_400_000
/// The part of the gold that can be seen, in points of the icon's 18 (Icon.swift draws it). The gold fills a shape
/// with a point at the bottom at 1.5; the bottom line of the icon, 1.6 points thick, covers the lowest 0.9 of it.
/// So the gold that can be seen begins at 2.4, is the full width of 14 from 5.9 to 12.5, and ends in a point at
/// 16. Its surface: 24.5, 92.4 and 24.5, in all 141.4.
let goldBottom = 2.4
let goldShapeSurface = 24.5 + 14 * (12.5 - 5.9) + 24.5

/// How much of the gold that can be seen lies below a height, in points.
func goldSurface(below y: Double) -> Double {
    if y <= goldBottom { return 0 }
    if y <= goldBottom + 3.5 { return 2 * (y - goldBottom) * (y - goldBottom) }
    if y <= 12.5 { return 24.5 + 14 * (y - goldBottom - 3.5) }
    if y < 16 { return goldShapeSurface - 2 * (16 - y) * (16 - y) }
    return goldShapeSurface
}

/// How high the gold reaches in the icon, in points from the bottom of its 18, for a fill from 0 to 1: so high
/// that the gold that can be seen covers that share. (Until 0.1.2 it was 18 points times the fill, which left
/// the first 8% below the shape, where nothing showed.)
func goldTop(fill: Double) -> Double {
    let want = goldShapeSurface * max(0, min(1, fill))
    if want <= 0 { return 0 }
    if want <= 24.5 { return goldBottom + (want / 2).squareRoot() }
    if want <= goldShapeSurface - 24.5 { return goldBottom + 3.5 + (want - 24.5) / 14 }
    if want < goldShapeSurface { return 16 - ((goldShapeSurface - want) / 2).squareRoot() }
    return 18
}

/// Stuck for this long: one quiet notification.
let stuckNoticeMs: Int64 = 3_600_000

func thousands(_ n: Int64) -> String {
    let s = String(n)
    var out = ""
    for (i, c) in s.reversed().enumerated() {
        if i > 0 && i % 3 == 0 { out.append(",") }
        out.append(c)
    }
    return String(out.reversed())
}

/// "2026-11-30 12:10:31" -> "12:10".
func clock(_ stamp: String) -> String {
    let parts = stamp.split(separator: " ")
    guard parts.count == 2 else { return stamp }
    return String(parts[1].prefix(5))
}

/// "12:10" from milliseconds since 1970, in the Mac's own time.
func clock(ms: Int64, zone: TimeZone = .current) -> String {
    let f = DateFormatter()
    f.timeZone = zone
    f.dateFormat = "HH:mm"
    return f.string(from: Date(timeIntervalSince1970: Double(ms) / 1000))
}

/// One line of the menu for one pass.
func menuLine(_ p: ProgressPass) -> String {
    let full = Int((Double(p.percent) * 20 / 100).rounded())
    let bar = String(repeating: "\u{2588}", count: full) + String(repeating: "\u{2591}", count: 20 - full)
    var line = "\(p.name)   \(bar) \(p.percent)%"
    switch p.state {
    case "under way":
        line += "   \(thousands(p.done)) of \(thousands(p.of)) \(p.unit)"
        if let end = p.expected_end { line += ", ready about \(clock(end))" } else if p.estimating { line += ", estimating" }
    case "complete":
        line += "   ready"
    default:
        line += "   \(p.state)"
    }
    return line
}

/// What the notices call the material of a source.
func material(_ source: String) -> String {
    switch source {
    case "tresorit": return "Your Tresorit documents"
    case "mail": return "Your mail"
    case "box": return "Your Box files"
    default: return "Your \(sourceName(source)) files"
    }
}

/// The notification when long work is done: what can now be searched, and how much of it. Of the passes that were
/// long, one by meaning before one by words, and the later source in the file before the earlier (so mail before
/// Tresorit, as until 0.1.3, and Box before both). The count is that of the source's pass by words: documents,
/// messages, files. By the sources the file names, never by the place of a pass in it.
func doneNotice(_ file: ProgressFile, long: Set<String>) -> String {
    let passes = file.passes
    let chosen = passes.reversed().first { $0.what == "meaning" && long.contains($0.name) }
        ?? passes.reversed().first { $0.what == "words" && long.contains($0.name) }
        ?? passes.first { $0.what == "words" }
    guard let pass = chosen else { return "Rust Data Search: the long work is done." }
    let words = passes.first { $0.source == pass.source && $0.what == "words" }
    let count = words.map { "\(thousands($0.done)) \($0.unit)" } ?? "\(thousands(pass.done)) \(pass.unit)"
    return "\(material(pass.source)) can now be searched by \(pass.what): \(count)."
}

/// Why the work is not moving, from the file and from whether the engine is running. Empty when it moves.
func pauseLine(_ file: ProgressFile, nowMs: Int64, engineRunning: Bool) -> String {
    if file.self_check == "did not pass" {
        return "Stopped: the engine's self-check did not pass"
    }
    for p in file.passes {
        switch p.state {
        case "waiting for mains power": return p.why.isEmpty ? "Paused: the Mac is on its battery, at 15% or below" : "Paused: \(p.why)"
        case "no model": return "Stopped: the model is not in use (\(p.why))"
        case "problem": return "Stopped: \(p.why)"
        default: break
        }
    }
    if nowMs - file.written_ms > staleMs {
        return engineRunning ? "Paused: the engine has not written for \((nowMs - file.written_ms) / 60_000) minutes" : "Paused: the Claude app is closed"
    }
    return ""
}

/// The whole decision, at one moment.
func decide(_ file: ProgressFile?, nowMs: Int64, engineRunning: Bool, memory: inout Memory) -> Look {
    var look = Look()
    guard let file = file, nowMs - file.written_ms <= forgottenMs else {
        // No file, one of another version, or one left by an engine that is no longer there: nothing to show.
        memory = Memory()
        return look
    }
    look.lines = file.passes.map(menuLine)
    let working = file.passes.filter { $0.underWay || $0.state == "waiting for mains power" || $0.state == "no model" || $0.state == "problem" }
    let underWay = file.passes.filter { $0.underWay }
    let longNow = underWay.contains { ($0.seconds_left ?? 0) > longWorkSeconds }

    if !memory.shown {
        guard longNow else { return look }
        memory.shown = true
        memory.startedMs = underWay.compactMap { $0.started_ms }.min() ?? file.written_ms
        memory.fill = 0
        memory.activeMs = max(0, file.written_ms - memory.startedMs)
        memory.lastWrittenMs = file.written_ms
        memory.stuckSinceMs = 0
        memory.stuckNoticeSent = false
    }
    for p in underWay { memory.long.insert(p.name) }

    // All done: the icon goes, with one notification. Not at once: after the words the model may begin a moment
    // later, and the long work is not over then.
    if working.isEmpty {
        // By the watcher's clock: the engine may write no more once its work is done (the Claude app closed).
        if memory.idleSinceMs == 0 { memory.idleSinceMs = nowMs }
        if nowMs - memory.idleSinceMs >= doneAfterMs {
            look.notices.append(doneNotice(file, long: memory.long))
            memory = Memory()
            return look
        }
        look.shown = true
        look.fill = memory.fill
        look.tooltip = "Finishing"
        return look
    }
    memory.idleSinceMs = 0

    look.shown = true
    look.pause = pauseLine(file, nowMs: nowMs, engineRunning: engineRunning)
    // The time at work: what passed between two files the engine wrote while nothing was paused. A gap longer
    // than the engine ever leaves while at work is a pause too (the Claude app closed, the Mac asleep).
    let step = file.written_ms - memory.lastWrittenMs
    if look.pause.isEmpty && step > 0 && step <= staleMs {
        memory.activeMs += step
    }
    memory.lastWrittenMs = max(memory.lastWrittenMs, file.written_ms)
    // Fill by time: the time at work, against that time and the time left of what is under way.
    let lefts = underWay.compactMap { $0.seconds_left }
    if let left = lefts.max() {
        let f = Double(memory.activeMs) / Double(memory.activeMs + left * 1000)
        if look.pause.isEmpty { memory.fill = max(memory.fill, min(max(f, 0), 0.99)) }
        look.tooltip = "Ready about \(clock(ms: file.written_ms + left * 1000))"
    } else {
        look.tooltip = "Estimating"
    }
    look.fill = memory.fill
    if !look.pause.isEmpty { look.tooltip = look.pause }

    // Stuck for more than an hour: one quiet notification, once.
    if look.pause.isEmpty {
        memory.stuckSinceMs = 0
    } else {
        if memory.stuckSinceMs == 0 { memory.stuckSinceMs = nowMs }
        if !memory.stuckNoticeSent && nowMs - memory.stuckSinceMs >= stuckNoticeMs {
            look.notices.append("Rust Data Search has not moved for more than an hour. \(look.pause).")
            memory.stuckNoticeSent = true
        }
    }
    return look
}
