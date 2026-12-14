// The checks of the watcher's deciding part (Sources/Core.swift), on made-up files of progress. Built together
// with Core.swift into a small program of its own and run by tools/check.sh on the Mac. It prints one line per
// check and ends with "watcher checks: passed" or the checks that failed.
import Foundation

var failed: [String] = []
var count = 0
func check(_ ok: Bool, _ what: String) {
    count += 1
    if !ok { failed.append(what) }
}

let utc = TimeZone(identifier: "UTC")!
let t0: Int64 = 1_796_000_000_000  // a moment in milliseconds since 1970

/// A made-up file of progress, version 1, as src/progress.rs writes it.
func file(written: Int64 = t0, v: Int = 1, tw: String = "complete", tm: String = "complete", mw: String = "complete", mm: String = "complete",
          tmLeft: Int64? = nil, mmLeft: Int64? = nil, mwLeft: Int64? = nil, started: Int64? = t0 - 600_000, estimating: Bool = false, why: String = "",
          messages: Int64 = 48_210, selfCheck: String? = nil) -> ProgressFile? {
    func pass(_ what: String, _ source: String, _ state: String, _ unit: String, _ done: Int64, _ of: Int64, _ left: Int64?) -> String {
        let underWay = state == "under way"
        let s = underWay ? (started.map { String($0) } ?? "null") : "null"
        let est = underWay && estimating
        let l = (underWay && !estimating) ? (left.map { String($0) } ?? "null") : "null"
        let end = (underWay && !estimating && left != nil) ? "\"2026-11-30 12:10:31\"" : "null"
        return """
        {"what":"\(what)","source":"\(source)","state":"\(state)","why":"\(why)","done":\(done),"of":\(of),"unit":"\(unit)","percent":\(of == 0 ? 0 : done * 100 / of),"as_of":"2026-11-30 01:00:00","started":null,"started_ms":\(s),"estimating":\(est),"seconds_left":\(l),"expected_end":\(end)}
        """
    }
    let text = """
    {"v":\(v),"engine":"0.1.18","written":"2026-11-30 01:00:00","written_ms":\(written),"process":5783,\(selfCheck.map { "\"self_check\":\"\($0)\"," } ?? "")"passes":[
    \(pass("words", "tresorit", tw, "documents", 35_005, 35_005, nil)),
    \(pass("meaning", "tresorit", tm, "texts", tm == "complete" ? 23_727 : 5_000, 23_727, tmLeft)),
    \(pass("words", "mail", mw, "messages", mw == "complete" ? messages : 1_000, messages, mwLeft)),
    \(pass("meaning", "mail", mm, "texts", mm == "complete" ? 40_000 : 100, 40_000, mmLeft))]}
    """
    return readProgress(text.data(using: .utf8)!)
}

// ---- Reading the file
check(file() != nil, "a file of version 1 is read")
check(file(v: 3) == nil, "a file of a later version is not read")

// ---- Version 2 (the engine from 0.2.0, with Box): passes by the source each names, in any number
/// A made-up file of progress, version 2, as src/progress.rs writes it from 0.2.0: Tresorit, mail and Box.
func file2(written: Int64 = t0, bw: String = "complete", bm: String = "complete", bwLeft: Int64? = nil, bmLeft: Int64? = nil,
           bwWhy: String = "", started: Int64? = t0 - 600_000, sources: [String] = ["tresorit", "mail", "box"]) -> ProgressFile? {
    func pass(_ what: String, _ source: String, _ state: String, _ unit: String, _ done: Int64, _ of: Int64, _ left: Int64?, _ why: String = "") -> String {
        let underWay = state == "under way"
        let s = underWay ? (started.map { String($0) } ?? "null") : "null"
        let l = underWay ? (left.map { String($0) } ?? "null") : "null"
        let end = (underWay && left != nil) ? "\"2026-12-03 12:10:31\"" : "null"
        return """
        {"what":"\(what)","source":"\(source)","state":"\(state)","why":"\(why)","done":\(done),"of":\(of),"unit":"\(unit)","percent":\(of == 0 ? 0 : done * 100 / of),"as_of":"2026-12-03 01:00:00","started":null,"started_ms":\(s),"estimating":false,"seconds_left":\(l),"expected_end":\(end)}
        """
    }
    var passes: [String] = []
    for source in sources {
        switch source {
        case "tresorit": passes += [pass("words", "tresorit", "complete", "documents", 38_869, 38_869, nil), pass("meaning", "tresorit", "complete", "texts", 25_000, 25_000, nil)]
        case "mail": passes += [pass("words", "mail", "complete", "messages", 122_645, 122_645, nil), pass("meaning", "mail", "complete", "texts", 148_000, 148_000, nil)]
        case "box": passes += [pass("words", "box", bw, "files", bw == "complete" ? 15_505 : 1_000, 15_505, bwLeft, bwWhy), pass("meaning", "box", bm, "texts", bm == "complete" ? 12_000 : 100, 12_000, bmLeft)]
        default: passes += [pass("words", source, "complete", "files", 5, 5, nil)]
        }
    }
    let text = """
    {"v":2,"engine":"0.2.0","written":"2026-12-03 01:00:00","written_ms":\(written),"process":5783,"self_check":"passed","passes":[\(passes.joined(separator: ","))]}
    """
    return readProgress(text.data(using: .utf8)!)
}
check(file2()?.passes.count == 6, "a file of version 2 is read, with its six passes")
check(file2(sources: ["tresorit", "mail"]) != nil, "a file of version 2 with any number of passes is read")
check(file2(sources: []) == nil, "a file of version 2 without passes is not read")
check(readProgress(#"{"v":2,"engine":"0.2.0","written":"x","written_ms":1,"process":1,"passes":[{"what":"","source":"box","state":"complete","why":"","done":0,"of":0,"unit":"files","percent":0,"as_of":"","started":null,"started_ms":null,"estimating":false,"seconds_left":null,"expected_end":null}]}"#.data(using: .utf8)!) == nil, "a pass of version 2 that names no kind of work is not read")
check(file2()?.passes.map { $0.name } ?? [] == ["Tresorit, words", "Tresorit, meaning", "Mail, words", "Mail, meaning", "Box, words", "Box, meaning"], "each pass is named by its own source, Box as Box: \(file2()?.passes.map { $0.name } ?? [])")
check(file2(sources: ["tresorit", "mail", "drive"])?.passes.last?.name == "Drive, words", "a source the watcher does not know yet is named as the file names it")
var b = Memory()
var lookB = decide(file2(bw: "under way", bwLeft: 7_200), nowMs: t0, engineRunning: true, memory: &b)
check(lookB.shown && lookB.lines.count == 6 && lookB.lines[4].hasPrefix("Box, words") && lookB.lines[4].contains("1,000 of 15,505 files"), "Box by words, under way: the icon and six bars: \(lookB.lines)")
lookB = decide(file2(written: t0 + 60_000, bw: "waiting for mains power", bwWhy: "text recognition in Box waits for mains power"), nowMs: t0 + 60_000, engineRunning: true, memory: &b)
check(lookB.pause == "Paused: text recognition in Box waits for mains power", "a wait for mains power that says why: said so: \(lookB.pause)")
lookB = decide(file2(written: t0 + 120_000, bm: "under way", bmLeft: 3_600), nowMs: t0 + 120_000, engineRunning: true, memory: &b)
lookB = decide(file2(written: t0 + 180_000), nowMs: t0 + 180_000, engineRunning: true, memory: &b)
lookB = decide(file2(written: t0 + 180_000), nowMs: t0 + 310_000, engineRunning: true, memory: &b)
check(!lookB.shown && lookB.notices == ["Your Box files can now be searched by meaning: 15,505 files."], "when Box is done: one notice naming Box, with its count of files: \(lookB.notices)")
var bw = Memory()
_ = decide(file2(bw: "under way", bwLeft: 7_200), nowMs: t0, engineRunning: true, memory: &bw)
_ = decide(file2(written: t0 + 60_000), nowMs: t0 + 60_000, engineRunning: true, memory: &bw)
lookB = decide(file2(written: t0 + 60_000), nowMs: t0 + 190_000, engineRunning: true, memory: &bw)
check(lookB.notices == ["Your Box files can now be searched by words: 15,505 files."], "Box by words alone: its own notice: \(lookB.notices)")
check(readProgress("not a file".data(using: .utf8)!) == nil, "a file that is no file of progress is not read")
check(thousands(48_210) == "48,210" && thousands(7) == "7" && thousands(1_000_000) == "1,000,000", "thousands are written with commas")
check(clock("2026-11-30 12:10:31") == "12:10", "a time of the file is shown as hours and minutes")
check(clock(ms: 0, zone: utc) == "00:00", "a time in milliseconds is shown in the Mac's own time")

// ---- Nothing, short work, long work
var m = Memory()
var look = decide(nil, nowMs: t0, engineRunning: true, memory: &m)
check(!look.shown, "no file: no long work to show")
look = decide(file(), nowMs: t0, engineRunning: true, memory: &m)
check(!look.shown && look.notices.isEmpty, "all complete: no long work and no notification")
look = decide(file(mm: "under way", mmLeft: 120), nowMs: t0, engineRunning: true, memory: &m)
check(!look.shown, "a few minutes of work are no long work")
look = decide(file(mm: "under way", estimating: true), nowMs: t0, engineRunning: true, memory: &m)
check(!look.shown, "work whose length is not known yet is no long work yet")
look = decide(file(tm: "under way", tmLeft: 3_600), nowMs: t0, engineRunning: true, memory: &m)
check(look.shown, "more than ten minutes left: the icon is shown")
check(look.tooltip.hasPrefix("Ready about "), "the pointer on it says when all should be ready: \(look.tooltip)")
check(look.pause.isEmpty, "nothing is paused")
check(look.lines.count == 4 && look.lines[1].hasPrefix("Tresorit, meaning") && look.lines[1].contains("ready about 12:10"), "the menu has the four bars, each with its own end: \(look.lines)")
check(look.lines[0].hasPrefix("Tresorit, words") && look.lines[2].hasPrefix("Mail, words") && look.lines[3].hasPrefix("Mail, meaning"), "in the order of the design")
// Started ten minutes ago, an hour left: a sixth of the way.
check(abs(look.fill - 600.0 / 4_200.0) < 0.001, "the gold fills by the time: \(look.fill)")
let first = look.fill
look = decide(file(written: t0 + 60_000, tm: "under way", tmLeft: 7_200), nowMs: t0 + 60_000, engineRunning: true, memory: &m)
check(look.fill == first, "a longer estimate does not take the gold back down")
look = decide(file(written: t0 + 120_000, tm: "under way", tmLeft: 600), nowMs: t0 + 120_000, engineRunning: true, memory: &m)
check(look.shown && look.fill > first, "once shown, it stays until the work is done, and fills on")
look = decide(file(written: t0 + 130_000, tm: "under way", estimating: true), nowMs: t0 + 130_000, engineRunning: true, memory: &m)
check(look.shown && look.tooltip == "Estimating", "while the engine estimates again, it says so")

// ---- Paused and stopped
look = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0 + 4 * 60_000, engineRunning: true, memory: &m)
check(look.pause.isEmpty, "a file four minutes old is no pause yet: one stretch of work can take that long: \(look.pause)")
look = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0 + 6 * 60_000, engineRunning: false, memory: &m)
check(look.pause == "Paused: the Claude app is closed" && look.tooltip == look.pause, "an old file and no engine: the Claude app is closed: \(look.pause)")
look = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0 + 6 * 60_000, engineRunning: true, memory: &m)
check(look.pause == "Paused: the engine has not written for 6 minutes", "an old file with the engine running: said plainly: \(look.pause)")
look = decide(file(written: t0 + 6 * 60_000, tm: "under way", tmLeft: 3_600, selfCheck: "did not pass"), nowMs: t0 + 6 * 60_000, engineRunning: true, memory: &m)
check(look.pause == "Stopped: the engine's self-check did not pass", "the self-check: \(look.pause)")
look = decide(file(written: t0 + 6 * 60_000, tm: "waiting for mains power"), nowMs: t0 + 6 * 60_000, engineRunning: true, memory: &m)
check(look.shown && look.pause.hasPrefix("Paused: the Mac is on its battery"), "the battery: \(look.pause)")
look = decide(file(written: t0 + 7 * 60_000, tm: "no model", why: "the model file is not the one expected"), nowMs: t0 + 7 * 60_000, engineRunning: true, memory: &m)
check(look.pause.hasPrefix("Stopped: the model is not in use"), "the model refused: \(look.pause)")

// ---- Stuck for more than an hour: one notification, once
var stuck = Memory()
_ = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0, engineRunning: true, memory: &stuck)
look = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0 + 7 * 60_000, engineRunning: false, memory: &stuck)
check(look.notices.isEmpty, "paused for minutes: no notification")
look = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0 + 68 * 60_000, engineRunning: false, memory: &stuck)
check(look.notices.count == 1 && look.notices[0].contains("more than an hour"), "paused for over an hour: one notification: \(look.notices)")
look = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0 + 90 * 60_000, engineRunning: false, memory: &stuck)
check(look.notices.isEmpty, "and only once")

// ---- Paused: the gold stands still (it once filled by the watcher's own clock,
// so a night with the Claude app closed left a full gold icon with hours still to go)
var still = Memory()
let before = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0, engineRunning: true, memory: &still).fill
look = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0 + 30 * 60_000, engineRunning: false, memory: &still)
check(look.fill == before, "paused for half an hour: the gold has not moved: \(before) then \(look.fill)")
look = decide(file(written: t0, tm: "under way", tmLeft: 3_600), nowMs: t0 + 63 * 60_000, engineRunning: false, memory: &still)
check(look.fill == before, "paused for over an hour: the gold has not moved: \(look.fill)")
look = decide(file(written: t0 + 64 * 60_000, tm: "under way", tmLeft: 3_000), nowMs: t0 + 64 * 60_000, engineRunning: true, memory: &still)
check(look.pause.isEmpty && look.fill > before && look.fill < 0.5, "at work again: it fills on from where it stood: \(look.fill)")

// ---- Done: the icon goes, with one notification that says something useful
var done = Memory()
_ = decide(file(tm: "under way", mm: "under way", tmLeft: 3_600, mmLeft: 7_200), nowMs: t0, engineRunning: true, memory: &done)
look = decide(file(written: t0 + 3 * 3_600_000), nowMs: t0 + 3 * 3_600_000, engineRunning: true, memory: &done)
check(look.shown && look.notices.isEmpty, "nothing under way for a moment: the icon stays, in case more follows")
look = decide(file(written: t0 + 3 * 3_600_000 + 130_000), nowMs: t0 + 3 * 3_600_000 + 130_000, engineRunning: true, memory: &done)
check(!look.shown, "nothing under way for two minutes: all done, the gold goes")
check(look.notices == ["Your mail can now be searched by meaning: 48,210 messages."], "one notification: \(look.notices)")
check(done == Memory(), "and the watcher starts afresh")
var tdone = Memory()
_ = decide(file(tm: "under way", tmLeft: 3_600), nowMs: t0, engineRunning: true, memory: &tdone)
_ = decide(file(written: t0 + 3_600_000), nowMs: t0 + 3_600_000, engineRunning: true, memory: &tdone)
look = decide(file(written: t0 + 3_730_000), nowMs: t0 + 3_730_000, engineRunning: true, memory: &tdone)
check(look.notices == ["Your Tresorit documents can now be searched by meaning: 35,005 documents."], "for Tresorit: \(look.notices)")

// ---- Between the words and the model: the icon does not go away in the middle of the long work
var gap = Memory()
_ = decide(file(mw: "under way", mm: "not looked at yet", mwLeft: 3_600), nowMs: t0, engineRunning: true, memory: &gap)
look = decide(file(written: t0 + 3_600_000, mm: "not looked at yet"), nowMs: t0 + 3_600_000, engineRunning: true, memory: &gap)
check(look.shown && look.notices.isEmpty, "the words done, the model not begun yet: the icon stays")
look = decide(file(written: t0 + 3_660_000, mm: "under way", estimating: true), nowMs: t0 + 3_660_000, engineRunning: true, memory: &gap)
check(look.shown && look.notices.isEmpty, "the model begins within two minutes: no notification, the icon stays")
look = decide(file(written: t0 + 9_000_000), nowMs: t0 + 9_000_000, engineRunning: true, memory: &gap)
look = decide(file(written: t0 + 9_130_000), nowMs: t0 + 9_130_000, engineRunning: true, memory: &gap)
check(!look.shown && look.notices == ["Your mail can now be searched by meaning: 48,210 messages."], "one notification at the very end: \(look.notices)")
var closed = Memory()
_ = decide(file(tm: "under way", tmLeft: 3_600), nowMs: t0, engineRunning: true, memory: &closed)
_ = decide(file(written: t0 + 3_600_000), nowMs: t0 + 3_600_000, engineRunning: true, memory: &closed)
look = decide(file(written: t0 + 3_600_000), nowMs: t0 + 3_730_000, engineRunning: false, memory: &closed)
check(!look.shown && look.notices.count == 1, "done, and the Claude app closed right after: still done after two minutes: \(look.notices)")

// ---- The engine removed while at work: its file stays as it was. After a day the icon goes, without a word.
var gone = Memory()
_ = decide(file(tm: "under way", tmLeft: 3_600), nowMs: t0, engineRunning: true, memory: &gone)
look = decide(file(tm: "under way", tmLeft: 3_600), nowMs: t0 + 25 * 3_600_000, engineRunning: false, memory: &gone)
check(!look.shown && look.notices.isEmpty, "a file more than a day old: no long work and no notification")

// ---- The gold: its share of the shape is the fill, from the first percent (at 3% the gold of 0.1.2 lay below the
// bottom of the shape, and nothing showed)
for f in [0.01, 0.033, 0.1, 0.25, 0.5, 0.75, 0.99] {
    let share = goldSurface(below: goldTop(fill: f)) / goldShapeSurface
    check(abs(share - f) < 0.005, "at a fill of \(f) the gold covers that share of the shape: \(share)")
}
check(goldSurface(below: goldTop(fill: 0)) == 0, "at a fill of 0 there is no gold")
check(goldSurface(below: goldTop(fill: 1)) == goldShapeSurface, "at a fill of 1 the shape is all gold")
check(goldTop(fill: 0.033) - goldBottom >= 1, "at 3% the gold rises at least a point above the bottom line of the icon: \(goldTop(fill: 0.033))")

// ---- The icon always in the menu bar (since 0.2.1): an empty outline when there is
// no long work, and a menu line to hide it until long work begins. Hiding lasts until then, or until the watcher
// is started again: nothing is remembered in a file.
var always = Memory()
var hidden = false
var lookA = decide(nil, nowMs: t0, engineRunning: true, memory: &always)
var barA = bar(lookA, hidden: &hidden)
check(barA.visible && barA.tooltip == "Rust Data Search: no progress from the engine has been read" && barA.offerHide, "no file: the icon is there, empty, and says it has read nothing: \(barA)")
lookA = decide(file2(), nowMs: t0, engineRunning: true, memory: &always)
barA = bar(lookA, hidden: &hidden)
check(barA.visible && lookA.fill == 0 && barA.tooltip == "Rust Data Search: no long work under way" && barA.offerHide, "all complete: the icon is there, empty, and the menu offers to hide it: \(barA)")
check(lookA.lines.count == 6 && lookA.lines.allSatisfy { $0.hasSuffix("ready") }, "all complete: the menu shows the bars, each ready: \(lookA.lines)")
lookA = decide(file2(bw: "under way", bwLeft: 120), nowMs: t0, engineRunning: true, memory: &always)
barA = bar(lookA, hidden: &hidden)
check(barA.visible && !lookA.shown && lookA.fill == 0, "a few minutes of work: the icon is there, empty: \(barA)")
hidden = true
lookA = decide(file2(), nowMs: t0, engineRunning: true, memory: &always)
barA = bar(lookA, hidden: &hidden)
check(!barA.visible && hidden, "hidden by the user, no long work: no icon: \(barA)")
lookA = decide(file2(written: t0 + 60_000, bw: "under way", bwLeft: 7_200), nowMs: t0 + 60_000, engineRunning: true, memory: &always)
barA = bar(lookA, hidden: &hidden)
check(barA.visible && !hidden && !barA.offerHide && barA.tooltip.hasPrefix("Ready about "), "hidden, then long work begins: the icon comes back by itself, filling, with no offer to hide it: \(barA)")
_ = decide(file2(written: t0 + 120_000), nowMs: t0 + 120_000, engineRunning: true, memory: &always)
lookA = decide(file2(written: t0 + 120_000), nowMs: t0 + 250_000, engineRunning: true, memory: &always)
barA = bar(lookA, hidden: &hidden)
check(!lookA.shown && lookA.notices.count == 1 && barA.visible && lookA.fill == 0, "the long work done: one notice, and the icon stays, empty again: \(barA)")
hidden = true
reopened(hidden: &hidden)
barA = bar(decide(file2(), nowMs: t0, engineRunning: true, memory: &always), hidden: &hidden)
check(barA.visible && !hidden, "hidden, then the watcher opened again from Applications: the icon is back at once: \(barA)")
var restarted = false
check(bar(decide(file2(), nowMs: t0, engineRunning: true, memory: &always), hidden: &restarted).visible, "the watcher started again: the icon is there, whatever was chosen before")

// ---- The text it writes holds no long dash
let all = [look.tooltip, look.pause, barA.tooltip, hideLine, bar(decide(nil, nowMs: t0, engineRunning: true, memory: &always), hidden: &restarted).tooltip] + look.lines + look.notices
check(!all.joined().contains("\u{2014}") && !all.joined().contains("\u{2015}"), "no long dash")

if failed.isEmpty {
    print("watcher checks: passed (\(count) checks)")
} else {
    print("watcher checks: FAILED, \(failed.count) of \(count):")
    failed.forEach { print("  " + $0) }
    exit(1)
}
