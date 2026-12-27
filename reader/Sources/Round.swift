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
let lasting: Set<String> = ["ok", "little-text", "empty", "password", "no-answer"]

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

/// The files for which the recognition did not answer, for the state: how many, and the first five with their reason.
func stuck(_ files: [String: Known], _ silent: [String: Silent]) -> (count: Int, examples: [Stuck]) {
    let paths = files.filter { path, k in (silent[path] != nil && lasting.contains(k.st)) || k.st == "try-again" || k.st == "no-answer" }.keys.sorted()
    let named = paths.prefix(5).map { path -> Stuck in
        guard let k = files[path] else { return Stuck(path: path, why: "") }
        if k.st == "try-again" || k.st == "no-answer" { return Stuck(path: path, why: k.why) }
        let kept = "what was read of it before is kept"
        return Stuck(path: path, why: silent[path]?.aside == true ? "\(setAside); \(kept)" : "the Mac's text recognition did not answer: read again at the next round; \(kept)")
    }
    return (paths.count, Array(named))
}

/// The reason of a file set aside.
let setAside = "the Mac's text recognition did not answer for it at \(mostSilentRounds) rounds in which it answered for other files: read again when it changes, or by a later version of the reader"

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

    if found.isEmpty && !memory.files.isEmpty {
        // Box Drive's folder is there and shows no file: signed out, most likely. Nothing is let go for as long as a
        // vanished file's text would be kept (0.2.3); only after that is the emptiness taken as it stands.
        let since = memory.emptySince ?? started.timeIntervalSince1970
        if started.timeIntervalSince1970 - since <= keepGoneFor {
            if memory.emptySince == nil {
                memory.emptySince = since
                if let d = try? JSONEncoder().encode(memory) { try? out.put(d, "memory.json") }
            }
            state.state = "empty"
            state.why = "Box Drive's folder is there but shows no file in the folders taken"
            state.held_until_ms = (since + keepGoneFor) * 1000
            if let d = try? JSONEncoder().encode(state) { try? out.put(d, "state.json") }
            return state
        }
    }
    memory.emptySince = nil

    var before = memory.files
    var gone = memory.gone ?? [:]
    var silent = memory.silent ?? [:]
    // What an earlier version of the reader set aside is tried again (0.2.3).
    var triedAgain: [String] = []
    if memory.reader != readerVersion {
        for (path, k) in before where k.st == "no-answer" { before[path] = Known(s: k.s, m: k.m, fp: k.fp, st: "try-again", why: noAnswer().why, c: 0, n: "", pg: k.pg) }
        for (path, g) in gone where g.known.st == "no-answer" { gone[path] = nil }
        triedAgain = silent.filter { $0.value.aside && before[$0.key]?.st == "ok" }.keys.sorted()
        silent = [:]
        memory.reader = readerVersion
    }
    // The repair of 0.2.1, once after the update (Repair, in Core.swift). Of the files gone, a suspect text is let
    // go at once: nothing takes it over. The files held that are suspect are read again, without borrowing a text.
    if memory.repair == nil {
        let suspect = suspects(memory, out)
        for path in suspect where gone[path] != nil { gone[path] = nil; out.remove(textName(path)) }
        memory.repair = Repair(pending: suspect.filter { before[$0] != nil }.sorted())
    }
    // The look after the update, once (0.2.2, and wider since 0.2.3): every PDF, picture and Pages file is read again
    // with the repair, for an earlier reader could leave a page or its Chinese lines out without a word (`toLookAtAgain`,
    // in Core.swift). It is counted from its own start. Of the files gone, none passes such a text on.
    if (memory.recheck ?? 0) < 2 {
        for (path, g) in gone where !toLookAtAgain([path: g.known]).isEmpty { gone[path] = nil; out.remove(textName(path)) }
        var r = memory.repair ?? Repair()
        r.pending = Array(Set(r.pending).union(toLookAtAgain(before))).sorted()
        r.read = 0; r.changed = 0
        memory.repair = r
        memory.recheck = 2
    }
    var repair = memory.repair ?? Repair()
    var pending = Set((repair.pending + triedAgain).filter { before[$0] != nil })
    let repairing = !pending.isEmpty
    var needMains = s.recognise ? [] : Set(repair.mains ?? [])
    // The text already held, by the fingerprint of the file's content: a file that is only moved or renamed, or
    // that vanished and came back, takes its text from here and is not read again. What is known of each content
    // (`verdict`), and which content's text each text file holds now (`holds`, with `places` the other way round):
    // kept up to date through the round, for a text file written anew in this round no longer holds the text it held
    // before it (0.2.1). Before, a later file could take the new text of an earlier one under its own name.
    var verdict: [String: Known] = [:]
    var holds: [String: String] = [:]
    var places: [String: Set<String>] = [:]
    func hold(_ path: String, _ fp: String?) {
        if let was = holds[path] { places[was]?.remove(path) }
        holds[path] = fp
        if let fp { places[fp, default: []].insert(path) }
    }
    for (path, g) in gone where lasting.contains(g.known.st) && !g.known.fp.isEmpty {
        verdict[g.known.fp] = g.known
        if g.known.st == "ok" { hold(path, g.known.fp) }
    }
    for (path, k) in before where lasting.contains(k.st) && !k.fp.isEmpty && !pending.contains(path) {
        verdict[k.fp] = k
        if k.st == "ok" { hold(path, k.fp) }
    }
    /// The text of a content from a place that holds it now, of the length known for it: a second guard.
    func borrowed(_ fp: String) -> (text: Data, known: Known)? {
        guard let v = verdict[fp], v.st == "ok" else { return nil }
        for from in (places[fp] ?? []).sorted() {
            if let text = out.read(textName(from)), recordedLength(String(decoding: text, as: UTF8.self)) == v.c { return (text, v) }
        }
        return nil
    }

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
        if let o = old, o.s == f.size, o.m == f.modifiedMs, !((o.st == "wait-mains" || o.st == "try-again") && s.recognise), !(pending.contains(f.path) && lasting.contains(o.st) && !needMains.contains(f.path)) {
            next[f.path] = o
            continue
        }
        toRead.append(f)
    }
    // What is new or changed goes before what is only read again: its text is held meanwhile (0.2.3).
    func onlyAgain(_ f: Found) -> Int {
        guard pending.contains(f.path), let o = before[f.path] else { return 0 }
        return lasting.contains(o.st) && o.s == f.size && o.m == f.modifiedMs ? 1 : 0
    }
    toRead = toRead.map { (onlyAgain($0), rank($0.path), $0) }.sorted { ($0.0, $0.1, $0.2.path) < ($1.0, $1.1, $1.2.path) }.map(\.2)

    var recognise = s.recognise
    var lastSave = now(), lastPower = now()
    let deadline = started.addingTimeInterval(s.seconds)
    var stoppedAt: Int?
    func noteRepair(_ st: inout RoundState) {
        st.repair = repairing ? (pending.isEmpty ? "done" : "under way") : ""
        st.repair_read = repair.read; st.repair_changed = repair.changed; st.repair_left = pending.count
    }
    func save(remaining: Int) {
        // The texts are written first and the catalog after them, so the engine never finds a catalog naming a
        // text that is not there yet.
        memory.files = next
        memory.gone = gone
        memory.silent = silent
        repair.pending = pending.sorted()
        repair.mains = needMains.intersection(pending).sorted()
        memory.repair = repair
        if let d = try? JSONEncoder().encode(memory) { try? out.put(d, "memory.json") }
        if let d = try? JSONSerialization.data(withJSONObject: ["v": 1, "paths": repair.changedPaths], options: [.sortedKeys]) { try? out.put(d, "repaired.json") }
        try? out.put(catalog(memory), "catalog.json")
        // The state as it stands, for the engine's bar of progress while a long round is under way.
        var now = count(next, found: found.count)
        now.to_read = remaining
        now.when_ms = Date().timeIntervalSince1970 * 1000
        noteRepair(&now)
        (now.stuck, now.stuck_examples) = stuck(next, silent)
        if let d = try? JSONEncoder().encode(now) { try? out.put(d, "state.json") }
    }
    // The files the recognition did not answer for in this round, and whether it answered for any other.
    var unanswered: [String: (file: Found, fp: String, pages: Int?)] = [:]
    var answeredForOthers = false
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
        let again = pending.contains(f.path)
        if !again, let k = verdict[fp], k.st != "ok" {
            // The same content was found to hold no text to take (a picture with almost no text, a password):
            // the verdict follows it.
            next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: k.st, why: k.why, c: 0, n: "", pg: k.pg)
            silent[f.path] = nil
        } else if !again, let (text, k) = borrowed(fp) {
            silent[f.path] = nil
            do {
                if holds[f.path] != fp {
                    try out.put(text, name)
                    hold(f.path, fp)
                }
                next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: "ok", why: "", c: k.c, n: k.n, pg: k.pg, tr: k.tr)
            } catch {
                next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: "failed", why: "its text could not be written: \((error as? ReadError)?.text ?? error.localizedDescription)", c: 0, n: "")
            }
        } else {
            let had = again ? out.read(name) : nil
            let answersBefore = recognitionAnswers
            let r = autoreleasepool { read(f.url, size: f.size, recognise: recognise) }
            if r.st == "try-again" {
                unanswered[f.path] = (f, fp, r.pages)
            } else {
                if recognitionAnswers > answersBefore { answeredForOthers = true }
                if r.st != "wait-mains" { silent[f.path] = nil }
            }
            defer {
                // Read again by the repair: done with it, unless it waits for mains power or for the recognition to
                // answer.
                if again && r.st != "wait-mains" && r.st != "try-again" {
                    pending.remove(f.path)
                    repair.read += 1
                    let same = next[f.path]?.st == before[f.path]?.st && (next[f.path]?.st != "ok" || had == Data(r.text.utf8))
                    if !same { repair.changed += 1 }
                    if !same && next[f.path]?.st == "ok" && !repair.changedPaths.contains(f.path) { repair.changedPaths.append(f.path) }
                }
            }
            if r.st == "ok" {
                do {
                    try out.put(Data(r.text.utf8), name)
                    next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: "ok", why: "", c: recordedLength(r.text), n: r.note, pg: r.pages, tr: r.partial ? 1 : nil)
                    hold(f.path, fp)
                    verdict[fp] = next[f.path]
                } catch {
                    next[f.path] = Known(s: f.size, m: f.modifiedMs, fp: fp, st: "failed", why: "its text could not be written: \((error as? ReadError)?.text ?? error.localizedDescription)", c: 0, n: "")
                }
            } else if again && r.st == "try-again", let o = before[f.path], lasting.contains(o.st) {
                // The repair could not read it again now: what was held of it stays until it can (0.2.2). A record that
                // held nothing yet, as one that waited for mains power, gives way to the real reason (0.2.3).
                next[f.path] = o
            } else if again && r.st == "wait-mains", let o = before[f.path], lasting.contains(o.st), o.fp == fp {
                // On battery what is held of it stays, and it stays on the list (0.2.3). Before, it left the search
                // until the Mac was on mains power.
                next[f.path] = o
                needMains.insert(f.path)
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
    // A file that got no answer: the round counts only when the recognition answered for another file, and after
    // enough such rounds in a row the file is set aside (`Silent`, in Core.swift).
    for (path, u) in unanswered {
        var one = silent[path].flatMap { $0.fp == u.fp ? $0 : nil } ?? Silent(fp: u.fp)
        if answeredForOthers { one.rounds += 1 }
        if one.rounds >= mostSilentRounds {
            one.aside = true
            if pending.remove(path) != nil { repair.read += 1 }
            if var kept = next[path], kept.st == "ok", kept.fp == u.fp {
                kept.s = u.file.size; kept.m = u.file.modifiedMs
                next[path] = kept // the text of this very content is held from before: it stays
            } else {
                next[path] = Known(s: u.file.size, m: u.file.modifiedMs, fp: u.fp, st: "no-answer", why: setAside, c: 0, n: "", pg: u.pages)
            }
        }
        silent[path] = one
    }
    silent = silent.filter { next[$0.key] != nil }
    // What vanished keeps its text for a while; what came back is no longer gone; what has been gone long enough
    // lets its text go, last, when the catalog no longer names it. What vanished from a place while its content is
    // held at another place now (a file moved or renamed) is let go at once: its text lives on at the new place.
    let moment = now().timeIntervalSince1970
    let heldNow = Set(next.values.filter { lasting.contains($0.st) && !$0.fp.isEmpty }.map(\.fp))
    var expired: [String] = []
    for (path, k) in before where next[path] == nil && lasting.contains(k.st) {
        // A file that vanished before the repair read it again: its text is not kept, nothing takes it over.
        if heldNow.contains(k.fp) || pending.contains(path) { expired.append(path) } else { gone[path] = Gone(known: k, at: moment) }
        pending.remove(path)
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
    noteRepair(&state)
    (state.stuck, state.stuck_examples) = stuck(next, silent)
    if let d = try? JSONEncoder().encode(state) { try? out.put(d, "state.json") }
    return state
}
