// Rust Data Search Reader: pulls the text out of the files of the folders of Box Drive that are to be taken in,
// and writes it where the engine takes it from, in the layout Tresorit Files gives its own index, so that the
// engine reads it as it reads that:
//   <out>/catalog.json                 {"v": 3, "entries": {"<path inside Box>": {s, m, st, c, n, pg, pw, tr}}}
//   <out>/text/<SHA-1 of the path>.txt  the whole text of one file (the path first brought to NFC)
// and beside them, for itself and for the engine's status:
//   <out>/memory.json                  what it read, by path, with the fingerprint of each file's content, so
//                                       that a file that is only moved or renamed is not read again
//   <out>/state.json                   the state of the round: how many files, read, waiting, left out by kind
//
// It reads only. It never writes, moves or deletes anything in Box Drive, and never makes Box Drive download a
// file: a file kept only online is left alone and counted. Everything it writes goes through `Out` below, which
// refuses any place outside its own folder. It opens no connection and starts no program. Started by the engine
// while the engine does its background work, it reads for a set time and ends; when the engine is gone, it ends.
//
// This file is the part that decides, written so that its checks run without Box: the walk, the memory, the
// catalog, the reading of zip files and of the text in Office files. Read.swift is the reading with Apple's
// PDFKit, Vision and AppKit.
import CryptoKit
import Compression
import Foundation

let readerVersion = "0.2.0"

// ---- What it is told -------------------------------------------------------------------------------------------

struct Settings {
    /// Box Drive's folder.
    var root: URL
    /// The folders to take, inside the root, as written in the engine's settings.
    var take: [String]
    /// Folders not to index: inside the folders to take, never read.
    var keepOut: [String]
    /// Its own folder: everything it writes goes there.
    var out: URL
    /// Whether text may be recognised in this round (on mains power only, as Tresorit Files does).
    var recognise: Bool
    /// How long this round may read before it ends, in seconds.
    var seconds: Double
}

struct Refusal: Error { let why: String }

func readSettings(_ args: [String]) -> Result<Settings, Refusal> {
    var root: String?, out: String?, take: [String] = [], keepOut: [String] = [], recognise = false, seconds = 600.0
    var i = 0
    func value() -> String? { i += 1; return i < args.count ? args[i] : nil }
    while i < args.count {
        switch args[i] {
        case "--root": root = value()
        case "--take": if let v = value() { take.append(v) }
        case "--keep-out": if let v = value() { keepOut.append(v) }
        case "--out": out = value()
        case "--recognise":
            guard let v = value(), v == "yes" || v == "no" else { return .failure(Refusal(why: "--recognise takes yes or no")) }
            recognise = v == "yes"
        case "--for":
            guard let v = value(), let s = Double(v), s > 0 else { return .failure(Refusal(why: "--for takes a number of seconds")) }
            seconds = s
        default: return .failure(Refusal(why: "an argument this reader does not know: \(args[i])"))
        }
        i += 1
    }
    guard let r = root, r.hasPrefix("/") else { return .failure(Refusal(why: "--root must name Box Drive's folder, from the top")) }
    guard let o = out, o.hasPrefix("/") else { return .failure(Refusal(why: "--out must name the reader's own folder, from the top")) }
    let tidy = { (s: String) in s.trimmingCharacters(in: CharacterSet(charactersIn: "/ ")) }
    let taken = take.map(tidy).filter { !$0.isEmpty }
    if taken.isEmpty { return .failure(Refusal(why: "no folder to take was given (--take)")) }
    if taken.contains(where: { $0.split(separator: "/").contains("..") }) { return .failure(Refusal(why: "a folder to take may not climb out of Box Drive's folder")) }
    let rootURL = URL(fileURLWithPath: r).standardizedFileURL, outURL = URL(fileURLWithPath: o).standardizedFileURL
    if inside(outURL.path, rootURL.path) || inside(rootURL.path, outURL.path) {
        return .failure(Refusal(why: "the reader's own folder may not lie inside Box Drive's folder, nor the other way round"))
    }
    return .success(Settings(root: rootURL, take: taken, keepOut: keepOut.map(tidy).filter { !$0.isEmpty }, out: outURL, recognise: recognise, seconds: seconds))
}

func inside(_ path: String, _ folder: String) -> Bool {
    path == folder || path.hasPrefix(folder.hasSuffix("/") ? folder : folder + "/")
}

// ---- Names compared as Box Drive and the Mac's disk compare them --------------------------------------------

/// Capitals and accents make no difference, and two spellings of one letter are one (as Tresorit Files compares
/// the folders of its settings).
func folded(_ s: String) -> String {
    s.precomposedStringWithCanonicalMapping.folding(options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive], locale: nil)
}

func keptOut(_ path: String, _ list: [String]) -> Bool {
    let p = folded(path)
    return list.contains { inside(p, folded($0)) }
}

// ---- What kind of file -----------------------------------------------------------------------------------------

enum Kind { case pdf, picture, word, wordOld, rtf, excel, powerpoint, pages, plain, leftOut }

func ending(_ name: String) -> String {
    let e = (name as NSString).pathExtension.lowercased()
    return e.isEmpty ? "(no ending)" : e
}

func kind(_ name: String) -> Kind {
    switch ending(name) {
    case "pdf": return .pdf
    case "jpg", "jpeg", "png", "tif", "tiff", "heic": return .picture
    case "docx", "docm": return .word
    case "doc": return .wordOld
    case "rtf": return .rtf
    case "xlsx", "xlsm": return .excel
    case "pptx", "pptm": return .powerpoint
    case "pages": return .pages
    case "txt", "csv", "md", "tsv": return .plain
    default: return .leftOut // website files, archives, old Excel and PowerPoint, and any other kind
    }
}

// ---- Its own folder: the one place it writes -------------------------------------------------------------------

struct Out {
    let folder: URL

    /// Every write goes through here, and only into the reader's own folder: written whole under another name
    /// and then put in place, so that the engine never reads half of a file.
    func put(_ data: Data, _ relative: String) throws {
        let target = folder.appendingPathComponent(relative).standardizedFileURL
        guard inside(target.path, folder.path), target.path != folder.path else { throw ReadError.refused("a place outside the reader's own folder: \(relative)") }
        try FileManager.default.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let temporary = target.deletingLastPathComponent().appendingPathComponent(".\(target.lastPathComponent).\(getpid()).tmp")
        try data.write(to: temporary, options: [.atomic])
        _ = try FileManager.default.replaceItemAt(target, withItemAt: temporary)
    }

    /// The one place it removes anything: a text of its own folder that no file has any more.
    func remove(_ relative: String) {
        let target = folder.appendingPathComponent(relative).standardizedFileURL
        guard inside(target.path, folder.path), target.path != folder.path else { return }
        try? FileManager.default.removeItem(at: target)
    }

    func read(_ relative: String) -> Data? {
        try? Data(contentsOf: folder.appendingPathComponent(relative))
    }
}

enum ReadError: Error {
    case refused(String)
    var text: String { switch self { case .refused(let s): return s } }
}

/// Where the text of a file lies: named by the SHA-1 fingerprint of its path, as Tresorit Files names its own.
func textName(_ path: String) -> String {
    let hex = Insecure.SHA1.hash(data: Data(path.precomposedStringWithCanonicalMapping.utf8)).map { String(format: "%02x", $0) }.joined()
    return "text/\(hex).txt"
}

func contentFingerprint(_ url: URL) -> String? {
    guard let data = try? Data(contentsOf: url, options: [.alwaysMapped]) else { return nil }
    return SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
}

/// The length of a text as the engine checks it: the way JavaScript counts, as Tresorit Files records it.
func recordedLength(_ text: String) -> Int { text.utf16.count }

// ---- The memory ------------------------------------------------------------------------------------------------

/// What the reader knows of one file.
struct Known: Codable, Equatable {
    var s: Int64          // size
    var m: Double         // date of change, in milliseconds since 1970
    var fp: String        // fingerprint of the content; empty when not taken (left out, kept only online)
    var st: String        // "ok", "left-out", "online-only", "wait-mains", "little-text", "password", "damaged", "too-large", "empty", "failed"
    var why: String       // for the status, when not ok
    var c: Int            // length of the text, when ok
    var n: String         // the note on how the text was read
    var pg: Int?          // pages, where known
    var tr: Int?          // 1 when only part could be read
}

struct Memory: Codable {
    var v: Int = 1
    var files: [String: Known] = [:]
    /// Files that vanished, with their text kept for a while (by `keepGoneFor`) though the catalog no longer names
    /// them: a folder that Box Drive shows empty for a moment, then fills again, costs no text recognition twice.
    var gone: [String: Gone]?
}

struct Gone: Codable {
    var known: Known
    /// When it vanished, in seconds since 1970.
    var at: Double
}

/// How long the text of a file that vanished is kept, in seconds: two days.
let keepGoneFor: Double = 2 * 24 * 3600

/// The state of the round, for the engine's status and its bar of progress.
struct RoundState: Codable {
    var v = 1
    var reader = readerVersion
    var when_ms: Double = 0
    /// "reading", "done" (all read that can be), "stopped" (the time was up, or the engine stopped it),
    /// "no-box" (Box Drive's folder is not there).
    var state = "reading"
    var why = ""
    var files = 0, read = 0, to_read = 0, wait_mains = 0, online_only = 0, little_text = 0, not_read = 0
    var left_out: [String: Int] = [:]
}

// ---- The walk --------------------------------------------------------------------------------------------------

struct Found {
    let path: String     // inside Box Drive's folder
    let url: URL
    let size: Int64
    let modifiedMs: Double
    let onlineOnly: Bool
}

/// The flag macOS puts on a file whose content is not on the disk (SF_DATALESS).
let datalessFlag: UInt32 = 0x4000_0000

/// Every file of the folders to take, outside the folders not to index, by name, size and date: nothing is opened.
func walk(_ s: Settings) -> (found: [Found], rootThere: Bool) {
    var isDir: ObjCBool = false
    guard FileManager.default.fileExists(atPath: s.root.path, isDirectory: &isDir), isDir.boolValue else { return ([], false) }
    var found: [Found] = []
    let rootPath = s.root.path
    for top in s.take {
        let start = s.root.appendingPathComponent(top)
        guard let e = FileManager.default.enumerator(at: start, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles, .skipsPackageDescendants]) else { continue }
        for case let url as URL in e {
            let full = url.standardizedFileURL.path
            guard inside(full, rootPath) else { continue }
            let path = String(full.dropFirst(rootPath.count + 1))
            if keptOut(path, s.keepOut) {
                e.skipDescendants()
                continue
            }
            var st = stat()
            guard lstat(full, &st) == 0, (st.st_mode & S_IFMT) == S_IFREG else { continue } // links are not followed
            let ms = Double(st.st_mtimespec.tv_sec) * 1000 + Double(st.st_mtimespec.tv_nsec / 1_000_000)
            found.append(Found(path: path.precomposedStringWithCanonicalMapping, url: url, size: Int64(st.st_size), modifiedMs: ms, onlineOnly: st.st_flags & datalessFlag != 0))
        }
    }
    found.sort { $0.path < $1.path }
    return (found, true)
}

// ---- Zip files: Word, Excel and PowerPoint of today, and Pages ------------------------------------------------

/// The parts of a zip file, by name, unpacked with Apple's own Compression. Only what a document needs is read:
/// stored and deflated parts, no part larger than `most` bytes once unpacked.
struct Zip {
    let data: Data
    var parts: [String: (method: UInt16, packed: Int, size: Int, at: Int)] = [:]

    init?(_ data: Data) {
        self.data = data
        let n = data.count
        guard n >= 22 else { return nil }
        func u16(_ i: Int) -> Int { Int(data[data.startIndex + i]) | Int(data[data.startIndex + i + 1]) << 8 }
        func u32(_ i: Int) -> Int { u16(i) | u16(i + 2) << 16 }
        var end = -1
        var i = n - 22
        while i >= max(0, n - 22 - 65_535) {
            if u32(i) == 0x0605_4b50 { end = i; break }
            i -= 1
        }
        guard end >= 0 else { return nil }
        let count = u16(end + 10)
        var at = u32(end + 16)
        for _ in 0..<count {
            guard at + 46 <= n, u32(at) == 0x0201_4b50 else { return nil }
            let method = UInt16(u16(at + 10)), packed = u32(at + 20), size = u32(at + 24)
            let nameLength = u16(at + 28), extra = u16(at + 30), comment = u16(at + 32), local = u32(at + 42)
            guard at + 46 + nameLength <= n else { return nil }
            let name = String(decoding: data[(data.startIndex + at + 46)..<(data.startIndex + at + 46 + nameLength)], as: UTF8.self)
            parts[name] = (method, packed, size, local)
            at += 46 + nameLength + extra + comment
        }
    }

    func part(_ name: String, most: Int = 200 << 20) -> Data? {
        guard let p = parts[name], p.size <= most, p.packed <= data.count else { return nil }
        func u16(_ i: Int) -> Int { Int(data[data.startIndex + i]) | Int(data[data.startIndex + i + 1]) << 8 }
        guard p.at + 30 <= data.count else { return nil }
        let start = p.at + 30 + u16(p.at + 26) + u16(p.at + 28)
        guard start + p.packed <= data.count else { return nil }
        let packed = data[(data.startIndex + start)..<(data.startIndex + start + p.packed)]
        switch p.method {
        case 0: return Data(packed)
        case 8:
            if p.size == 0 { return Data() }
            var out = Data(count: p.size)
            let written = out.withUnsafeMutableBytes { o in
                packed.withUnsafeBytes { i in
                    compression_decode_buffer(o.bindMemory(to: UInt8.self).baseAddress!, p.size, i.bindMemory(to: UInt8.self).baseAddress!, p.packed, nil, COMPRESSION_ZLIB)
                }
            }
            return written == p.size ? out : nil
        default: return nil
        }
    }
}

/// The text of the XML parts of an Office file: the characters inside the elements named `text`, with a line
/// end after each element named in `lines` and a tab for each named in `tabs`. Nothing outside the part is read:
/// the parser resolves no outside entity.
final class TextOfXML: NSObject, XMLParserDelegate {
    let text: Set<String>, lines: Set<String>, tabs: Set<String>
    var out = "", inText = 0
    var skipNumbersOf: Set<String> = []
    init(text: Set<String>, lines: Set<String>, tabs: Set<String> = []) { self.text = text; self.lines = lines; self.tabs = tabs }

    static func read(_ data: Data, text: Set<String>, lines: Set<String>, tabs: Set<String> = []) -> String {
        let me = TextOfXML(text: text, lines: lines, tabs: tabs)
        let p = XMLParser(data: data)
        p.shouldResolveExternalEntities = false
        p.delegate = me
        _ = p.parse()
        return me.out
    }

    func parser(_ parser: XMLParser, didStartElement name: String, namespaceURI: String?, qualifiedName: String?, attributes: [String: String] = [:]) {
        if text.contains(name) { inText += 1 }
        if tabs.contains(name) { out += "\t" }
    }
    func parser(_ parser: XMLParser, didEndElement name: String, namespaceURI: String?, qualifiedName: String?) {
        if text.contains(name) { inText -= 1 }
        if lines.contains(name) && !out.hasSuffix("\n") && !out.isEmpty { out += "\n" }
    }
    func parser(_ parser: XMLParser, foundCharacters s: String) {
        if inText > 0 { out += s }
    }
}

/// The parts of a zip whose names match, in the order of the number in their names (slide2 before slide10).
func numberedParts(_ zip: Zip, prefix: String, suffix: String = ".xml") -> [String] {
    let names = zip.parts.keys.filter { $0.hasPrefix(prefix) && $0.hasSuffix(suffix) && !$0.dropFirst(prefix.count).contains("/") }
    func number(_ s: String) -> Int { Int(s.dropFirst(prefix.count).dropLast(suffix.count).filter(\.isNumber)) ?? 0 }
    return names.sorted { (number($0), $0) < (number($1), $1) }
}

func wordText(_ zip: Zip) -> String? {
    guard let body = zip.part("word/document.xml") else { return nil }
    var parts = [body]
    for prefix in ["word/header", "word/footer"] { parts += numberedParts(zip, prefix: prefix).compactMap { zip.part($0) } }
    for name in ["word/footnotes.xml", "word/endnotes.xml"] { if let d = zip.part(name) { parts.append(d) } }
    return parts.map { TextOfXML.read($0, text: ["w:t"], lines: ["w:p", "w:br", "w:cr"], tabs: ["w:tab"]) }.filter { !$0.isEmpty }.joined(separator: "\n")
}

func powerpointText(_ zip: Zip) -> String? {
    let slides = numberedParts(zip, prefix: "ppt/slides/slide")
    if slides.isEmpty { return nil }
    let notes = numberedParts(zip, prefix: "ppt/notesSlides/notesSlide")
    return (slides + notes).compactMap { zip.part($0) }.map { TextOfXML.read($0, text: ["a:t"], lines: ["a:p", "a:br"]) }.filter { !$0.isEmpty }.joined(separator: "\n")
}

func excelText(_ zip: Zip) -> String? {
    guard zip.parts["xl/workbook.xml"] != nil else { return nil }
    var parts: [String] = []
    if let shared = zip.part("xl/sharedStrings.xml") { parts.append(TextOfXML.read(shared, text: ["t"], lines: ["si"])) }
    // Numbers and words written in the cells themselves (the words used once are in the shared list above).
    for sheet in numberedParts(zip, prefix: "xl/worksheets/sheet") {
        guard let d = zip.part(sheet) else { continue }
        let cells = CellsOfSheet()
        let p = XMLParser(data: d)
        p.shouldResolveExternalEntities = false
        p.delegate = cells
        _ = p.parse()
        if !cells.out.isEmpty { parts.append(cells.out) }
    }
    return parts.filter { !$0.isEmpty }.joined(separator: "\n")
}

/// The values of a sheet that are not in the shared list: numbers, and words written in the cell itself.
final class CellsOfSheet: NSObject, XMLParserDelegate {
    var out = "", shared = false, inValue = false, row: [String] = [], cell = ""
    func parser(_ parser: XMLParser, didStartElement name: String, namespaceURI: String?, qualifiedName: String?, attributes: [String: String] = [:]) {
        switch name {
        case "c": shared = attributes["t"] == "s"; cell = ""
        case "v", "t": inValue = true
        default: break
        }
    }
    func parser(_ parser: XMLParser, didEndElement name: String, namespaceURI: String?, qualifiedName: String?) {
        switch name {
        case "v", "t": inValue = false
        case "c": if !shared && !cell.isEmpty { row.append(cell) }
        case "row": if !row.isEmpty { out += row.joined(separator: "\t") + "\n" }; row = []
        default: break
        }
    }
    func parser(_ parser: XMLParser, foundCharacters s: String) { if inValue { cell += s } }
}

// ---- Text recognition: what is little text, and the note --------------------------------------------------------

/// A picture whose recognised text has fewer letters and digits than this is left out: a photograph with a stray
/// word on it is no document.
let leastLettersOfAPicture = 20

/// A page of a PDF with fewer letters and digits than this in it is taken for a scan, and its text recognised.
let leastLettersOfAPage = 16

/// At most this many pages of one file go through text recognition, as Tresorit Files does.
let mostRecognisedPages = 150

func letters(_ s: String) -> Int { s.unicodeScalars.filter { CharacterSet.alphanumerics.contains($0) }.count }

/// The note on how a text was read, in the words the engine reads in the notes of Tresorit Files.
func recognitionNote(read: Int, of pages: Int, beyond: Int) -> String {
    var note = "\(read) of \(pages) page(s) read by text recognition (OCR, Mac built-in); recognised text can contain errors"
    if beyond > 0 { note += "; \(beyond) further scanned page(s) beyond the \(mostRecognisedPages)-page limit were not read" }
    return note
}

/// Whether a character is Chinese (the ideographs and their punctuation).
func isChinese(_ u: Unicode.Scalar) -> Bool {
    switch u.value {
    case 0x3000...0x303F, 0x3400...0x4DBF, 0x4E00...0x9FFF, 0xF900...0xFAFF, 0xFF00...0xFFEF, 0x20000...0x2FA1F: return true
    default: return false
    }
}

// ---- The catalog -----------------------------------------------------------------------------------------------

/// The catalog in the layout of Tresorit Files, version 3, from the memory.
func catalog(_ memory: Memory) -> Data {
    var entries: [String: Any] = [:]
    for (path, k) in memory.files {
        var e: [String: Any] = ["s": k.s, "m": k.m, "st": k.st]
        if k.st == "ok" {
            e["c"] = k.c
            if !k.n.isEmpty { e["n"] = k.n }
            if let pg = k.pg { e["pg"] = pg }
            if let tr = k.tr { e["tr"] = tr }
        }
        entries[path] = e
    }
    return (try? JSONSerialization.data(withJSONObject: ["v": 3, "entries": entries], options: [.sortedKeys])) ?? Data()
}
