// One round of the reader: look at the folders by name, size and date, read what is new or changed, carry the
// text of a file that was only moved or renamed, let go of what is gone, and write the catalog. It ends when all
// is read that can be, when its time is up, or when the engine that started it is gone. What it has read until
// then is kept: the next round goes on from there.
import Foundation
import IOKit.ps

enum Power {
    /// The Mac's own answer, from the power sources it lists.
    static func onMains() -> Bool {
        guard let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue() else { return true }
        guard let kind = IOPSGetProvidingPowerSourceType(info)?.takeUnretainedValue() as String? else { return true }
        return kind != kIOPMBatteryPowerKey
    }
}

/// Whether the engine that started the reader is still there. When it is gone, the system makes the reader a
/// child of its first process.
func engineGone() -> Bool { getppid() == 1 }

/// The order of reading: what is quick first, so that most of Box is searchable by words early; pictures, which
/// all go through text recognition, last.
private func rank(_ path: String) -> Int {
    switch kind(path) {
    case .plain, .word, .wordOld, .rtf, .excel, .powerpoint: return 0
    case .pdf: return 1
    case .pages: return 2
    case .picture: return 3
    case .leftOut: return 4
    }
}

/// What a reading found that does not change with the power or with time: kept by the content of the file.
let lasting: Set<String> = ["ok", "little-text", "empty", "password"]

/// The figures of a round, from what the reader knows of each file.
func count(_ files: [String: Known], found: Int) -> RoundState {
    var state = RoundState()
    state.files = found
    for (path, k) in files {
        switch k.st {
        case "ok": state.read += 1
        case "wait-mains": state.wait_mains += 1
        case "online-only": state.online_only += 1
        case "little-text": state.little_text += 1
        case "left-out": state.left_out[ending(path), default: 0] += 1
        default: state.not_read += 1
        }
    }
    return state
}

func runRound(_ s: Settings, now: () -> Date = Date.init) -> RoundState {
    let out = Out(folder: s.out)
    let started = now()
    var state = RoundState()
    state.when_ms = started.timeIntervalSince1970 * 1000
    var memory = out.read("memory.json").flatMap { try? JSONDecoder().decode(Memory.self, from: $0) } ?? Memory()
    if memory.v != 1 { memory = Memory() }

    let (found, rootThere) = walk(s)
    if !rootThere {
        // Box Drive is not running, or not signed in: nothing is let go, and the catalog stays as it was.
        state.state = "no-box"
        state.why = "Box Drive's folder is not there: \(s.root.path)"
        if let d = try? JSONEncoder().encode(state) { try? out.put(d, "state.json") }
        return state
    }

    let before = memory.files
    var gone = memory.gone ?? [:]
    // The text already held, by the fingerprint of the file's content: a file that is only moved or renamed, or
    // that vanished and came back, takes its text from here and is not read again.
    var byContent: [String: String] = [:]
    var held: [String: Known] = [:]
    for (path, g) in gone where lasting.contains(g.known.st) && !g.known.fp.isEmpty { byContent[g.known.fp] = path; held[path] = g.known }
    for (path, k) in before where lasting.contains(k.st) && !k.fp.isEmpty { byContent[k.fp] = path; held[path] = k }

    var next: [String: Known] = [:]
    var toRead: [Found] = []
    for f in found {
        let old = before[f.path]
        if f.onlineOnly {
            // Kept only online: never opened, so Box Drive downloads nothing. What was read of it before, while it
            // was on the disk unchanged, is kept.
            if let o = old, o.st == "ok", o.s == f.size, o.m == f.modifiedMs { next[f.path] = o } else {
                next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: "", st: "online-only", why: "kept only online by Box Drive", c: 0, n: "")
            }
            continue
        }
        if kind(f.path) == .leftOut {
            next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: "", st: "left-out", why: "a kind of file that is not read", c: 0, n: "")
            continue
        }
        if let o = old, o.s == f.size, o.m == f.modifiedMs, !(o.st == "wait-mains" && s.recognise) {
            next[f.path] = o
            continue
        }
        toRead.append(f)
    }
    toRead.sort { (rank($0.path), $0.path) < (rank($1.path), $1.path) }

    var recognise = s.recognise
    var lastSave = now(), lastPower = now()
    let deadline = started.addingTimeInterval(s.seconds)
    var stoppedAt: Int?
    func save(remaining: Int) {
        // The texts are written first and the catalog after them, so the engine never finds a catalog naming a
        // text that is not there yet.
        memory.files = next
        memory.gone = gone
        if let d = try? JSONEncoder().encode(memory) { try? out.put(d, "memory.json") }
        try? out.put(catalog(memory), "catalog.json")
        // The state as it stands, for the engine's bar of progress while a long round is under way.
        var now = count(next, found: found.count)
        now.to_read = remaining
        now.when_ms = Date().timeIntervalSince1970 * 1000
        if let d = try? JSONEncoder().encode(now) { try? out.put(d, "state.json") }
    }
    for (i, f) in toRead.enumerated() {
        if now() >= deadline || engineGone() { stoppedAt = i; break }
        if recognise && now().timeIntervalSince(lastPower) >= 30 {
            lastPower = now()
            if !onMains() { recognise = false } // on its battery: no more text recognition in this round
        }
        let name = textName(f.path)
        guard let fp = contentFingerprint(f.url) else {
            next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: "", st: "failed", why: "the file could not be opened", c: 0, n: "")
            continue
        }
        if let from = byContent[fp], let k = held[from], k.st != "ok" {
            // The same content was found to hold no text to take (a picture with almost no text, a password):
            // the verdict follows it.
            next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: k.st, why: k.why, c: 0, n: "", pg: k.pg)
        } else if let from = byContent[fp], let k = held[from], let text = out.read(textName(from)) {
            if from != f.path { try? out.put(text, name) }
            next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: "ok", why: "", c: k.c, n: k.n, pg: k.pg, tr: k.tr)
        } else {
            let r = autoreleasepool { read(f.url, size: f.size, recognise: recognise) }
            if r.st == "ok" {
                do {
                    try out.put(Data(r.text.utf8), name)
                    next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: "ok", why: "", c: recordedLength(r.text), n: r.note, pg: r.pages, tr: r.partial ? 1 : nil)
                    byContent[fp] = f.path
                } catch {
                    next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: "failed", why: "its text could not be written: \((error as? ReadError)?.text ?? error.localizedDescription)", c: 0, n: "")
                }
            } else {
                next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: r.st, why: r.why, c: 0, n: "", pg: r.pages)
            }
        }
        if now().timeIntervalSince(lastSave) >= 30 {
            lastSave = now()
            save(remaining: toRead.count - i - 1)
        }
    }
    if let at = stoppedAt {
        // Not read in this round: what was held of a changed file stays until it is read again.
        for f in toRead[at...] { if let o = before[f.path] { next[f.path] = o } }
    }
    // What vanished keeps its text for a while; what came back is no longer gone; what has been gone long enough
    // lets its text go, last, when the catalog no longer names it. What vanished from a place while its content is
    // held at another place now (a file moved or renamed) is let go at once: its text lives on at the new place.
    let moment = now().timeIntervalSince1970
    let heldNow = Set(next.values.filter { lasting.contains($0.st) && !$0.fp.isEmpty }.map(\.fp))
    var expired: [String] = []
    for (path, k) in before where next[path] == nil && lasting.contains(k.st) {
        if heldNow.contains(k.fp) { expired.append(path) } else { gone[path] = Gone(known: k, at: moment) }
    }
    for path in gone.keys where next[path] != nil { gone[path] = nil }
    expired += gone.filter { moment - $0.value.at > keepGoneFor || heldNow.contains($0.value.known.fp) }.map(\.key)
    for path in expired { gone[path] = nil }
    save(remaining: stoppedAt.map { toRead.count - $0 } ?? 0)
    for path in expired { out.remove(textName(path)) }

    let counted = count(next, found: found.count)
    state.files = counted.files; state.read = counted.read; state.wait_mains = counted.wait_mains
    state.online_only = counted.online_only; state.little_text = counted.little_text; state.not_read = counted.not_read
    state.left_out = counted.left_out
    state.state = stoppedAt == nil ? "done" : "stopped"
    if let at = stoppedAt { state.why = engineGone() ? "the engine stopped" : "the time of the round was up"; state.to_read = toRead.count - at }
    state.when_ms = now().timeIntervalSince1970 * 1000
    if let d = try? JSONEncoder().encode(state) { try? out.put(d, "state.json") }
    return state
}
