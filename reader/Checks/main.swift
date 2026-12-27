// The checks of the reader, on made-up files only, in a folder under work/ that stands in for Box Drive. The
// made-up scans and pictures are drawn here. Nothing of Box Drive itself is read.
//   reader-checks <an empty folder under work/>
import AppKit
import Compression
import CryptoKit
import Foundation
import Vision

var passed = 0, failed = 0
func check(_ label: String, _ ok: Bool, _ detail: @autoclosure () -> String = "") {
    if ok { passed += 1 } else { failed += 1; print("FAILED  \(label)\n        \(detail())") }
}

guard CommandLine.arguments.count == 2 else { print("give an empty folder under work/"); exit(2) }
let top = URL(fileURLWithPath: CommandLine.arguments[1]).standardizedFileURL
try? FileManager.default.removeItem(at: top)
let box = top.appendingPathComponent("Box-Box"), out = top.appendingPathComponent("RustDataSearch/box")
try! FileManager.default.createDirectory(at: box, withIntermediateDirectories: true)

func put(_ relative: String, _ data: Data) {
    let u = box.appendingPathComponent(relative)
    try! FileManager.default.createDirectory(at: u.deletingLastPathComponent(), withIntermediateDirectories: true)
    try! data.write(to: u)
}

/// A zip of the given parts, each packed with Compression's DEFLATE (raw, as zip files hold it).
func zip(_ parts: [(String, String)]) -> Data {
    var body = Data(), directory = Data()
    func le(_ v: Int, _ n: Int) -> Data { Data((0..<n).map { UInt8((v >> (8 * $0)) & 0xff) }) }
    for (name, text) in parts {
        let raw = Data(text.utf8)
        var packed = Data(count: raw.count + 1024)
        let n = packed.withUnsafeMutableBytes { o in raw.withUnsafeBytes { i in compression_encode_buffer(o.bindMemory(to: UInt8.self).baseAddress!, raw.count + 1024, i.bindMemory(to: UInt8.self).baseAddress!, raw.count, nil, COMPRESSION_ZLIB) } }
        packed = packed.prefix(n)
        let at = body.count
        let local: [(Int, Int)] = [(0x0403_4b50, 4), (20, 2), (0, 2), (8, 2), (0, 4), (0, 4), (packed.count, 4), (raw.count, 4), (name.utf8.count, 2), (0, 2)]
        for (v, n) in local { body.append(le(v, n)) }
        body.append(Data(name.utf8)); body.append(packed)
        let central: [(Int, Int)] = [(0x0201_4b50, 4), (20, 2), (20, 2), (0, 2), (8, 2), (0, 4), (0, 4), (packed.count, 4), (raw.count, 4), (name.utf8.count, 2), (0, 2), (0, 2), (0, 2), (0, 2), (0, 4), (at, 4)]
        for (v, n) in central { directory.append(le(v, n)) }
        directory.append(Data(name.utf8))
    }
    var all = body + directory
    let end: [(Int, Int)] = [(0x0605_4b50, 4), (0, 2), (0, 2), (parts.count, 2), (parts.count, 2), (directory.count, 4), (body.count, 4), (0, 2)]
    for (v, n) in end { all.append(le(v, n)) }
    return all
}

/// A made-up picture with the lines drawn on it in black on white.
func picture(_ lines: [String], size: Double = 40) -> CGImage {
    let img = NSImage(size: NSSize(width: 1400, height: 120 + Double(lines.count) * size * 1.6))
    img.lockFocus()
    NSColor.white.setFill(); NSRect(origin: .zero, size: img.size).fill()
    for (i, l) in lines.enumerated() {
        (l as NSString).draw(at: NSPoint(x: 40, y: img.size.height - 80 - Double(i + 1) * size * 1.6), withAttributes: [.font: NSFont.systemFont(ofSize: size), .foregroundColor: NSColor.black])
    }
    img.unlockFocus()
    return img.cgImage(forProposedRect: nil, context: nil, hints: nil)!
}

func png(_ image: CGImage) -> Data { NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])! }

/// A PDF of one page: with its text written in it, or with only a picture of the text (a made-up scan).
func pdf(text: String? = nil, scan: CGImage? = nil) -> Data {
    let data = NSMutableData()
    var box = CGRect(x: 0, y: 0, width: 595, height: 842)
    let ctx = CGContext(consumer: CGDataConsumer(data: data as CFMutableData)!, mediaBox: &box, nil)!
    ctx.beginPDFPage(nil)
    if let t = text {
        NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
        (t as NSString).draw(in: NSRect(x: 50, y: 400, width: 500, height: 400), withAttributes: [.font: NSFont.systemFont(ofSize: 14)])
        NSGraphicsContext.current = nil
    }
    if let s = scan { ctx.draw(s, in: CGRect(x: 30, y: 500, width: 535, height: 535 * Double(s.height) / Double(s.width))) }
    ctx.endPDFPage()
    ctx.closePDF()
    return data as Data
}

// ---- The made-up Box -----------------------------------------------------------------------------------------
put("Shared Library/plain.txt", Data("The made-up word wagtailcress4417 stands in a plain text.".utf8))
put("Shared Library/letter.docx", zip([("word/document.xml", "<w:document xmlns:w=\"x\"><w:body><w:p><w:r><w:t>Dear supplier, the made-up word </w:t></w:r><w:r><w:t>plovermint2290</w:t></w:r></w:p><w:p><w:r><w:t>Second</w:t></w:r><w:r><w:tab/><w:t>line</w:t></w:r></w:p></w:body></w:document>"), ("word/footer1.xml", "<w:ftr xmlns:w=\"x\"><w:p><w:r><w:t>Footer of the letter</w:t></w:r></w:p></w:ftr>")]))
put("Shared Library/prices.xlsx", zip([("xl/workbook.xml", "<workbook/>"), ("xl/sharedStrings.xml", "<sst><si><t>Price list</t></si><si><t>larkspurvane3381</t></si></sst>"), ("xl/worksheets/sheet1.xml", "<worksheet><sheetData><row><c t=\"s\"><v>0</v></c><c><v>12.5</v></c><c t=\"inlineStr\"><is><t>written here</t></is></c></row></sheetData></worksheet>")]))
put("Shared Library/slides.pptx", zip([("ppt/slides/slide10.xml", "<p:sld xmlns:a=\"x\" xmlns:p=\"y\"><a:p><a:r><a:t>Tenth slide</a:t></a:r></a:p></p:sld>"), ("ppt/slides/slide2.xml", "<p:sld xmlns:a=\"x\" xmlns:p=\"y\"><a:p><a:r><a:t>Second slide nuthatchfern6602</a:t></a:r></a:p></p:sld>")]))
put("Shared Library/notes.pdf", pdf(text: "A made-up PDF with text in it: the word kestrelbloom5530, and the order of supply."))
let scanLines = ["Atenção: inspeção da solução ácida", "Supply contract number 7731", "Especificación técnica del año 2026"]
put("Shared Library/scan.pdf", pdf(scan: picture(scanLines)))
put("Shared Library/Pictures/label.png", png(picture(["Contrato de fornecimento: atenção", "供应协议 合同编号"])))
put("Shared Library/Pictures/photo.png", png(picture(["ok"], size: 30)))
put("Shared Library/site/script.js", Data("var x = 1;".utf8))
put("Shared Library/Kept out/secret.txt", Data("The made-up word grebeshadow8812 lies in a folder kept out.".utf8))
put("Outside the folders/invoice.txt", Data("The made-up word ospreyglen7740 lies outside the folders taken.".utf8))
put("Shared Library/Accents/Relac\u{0327}a\u{0303}o.txt", Data("A name written in the decomposed form.".utf8))

/// What the made-up Box looks like, down to the dates and flags: the reader must leave it exactly so.
func boxState() -> [String] {
    var lines: [String] = []
    let e = FileManager.default.enumerator(atPath: box.path)!
    for case let p as String in e {
        var st = stat()
        lstat(box.appendingPathComponent(p).path, &st)
        lines.append("\(p) \(st.st_size) \(st.st_mtimespec.tv_sec).\(st.st_mtimespec.tv_nsec) \(st.st_ctimespec.tv_sec).\(st.st_ctimespec.tv_nsec) \(st.st_flags) \(st.st_mode)")
    }
    return lines.sorted()
}

func settings(_ extra: [String] = [], recognise: Bool) -> Settings {
    let args = ["--root", box.path, "--take", "Shared Library", "--keep-out", "shared library/kept OUT", "--out", out.path, "--recognise", recognise ? "yes" : "no"] + extra
    guard case .success(let s) = readSettings(args) else { fatalError("the settings of the checks were refused") }
    return s
}

func catalogNow() -> [String: [String: Any]] {
    let d = (try? Data(contentsOf: out.appendingPathComponent("catalog.json"))) ?? Data()
    let raw = (try? JSONSerialization.jsonObject(with: d)) as? [String: Any] ?? [:]
    check("the catalog is version 3", raw["v"] as? Int == 3, "\(raw["v"] ?? "none")")
    return raw["entries"] as? [String: [String: Any]] ?? [:]
}

func text(_ path: String) -> String? {
    (try? Data(contentsOf: out.appendingPathComponent(textName(path)))).map { String(decoding: $0, as: UTF8.self) }
}

// ---- The settings ----------------------------------------------------------------------------------------------
func refused(_ args: [String]) -> Bool { if case .failure = readSettings(args) { return true }; return false }
check("a reader without a folder to take is refused", refused(["--root", box.path, "--out", out.path]))
check("its own folder inside Box Drive's is refused", refused(["--root", box.path, "--take", "a", "--out", box.appendingPathComponent("x").path]))
check("a folder to take that climbs out is refused", refused(["--root", box.path, "--take", "../Documents", "--out", out.path]))
check("an argument it does not know is refused", refused(["--root", box.path, "--take", "a", "--out", out.path, "--send", "x"]))
check("--recognise takes yes or no only", refused(["--root", box.path, "--take", "a", "--out", out.path, "--recognise", "maybe"]))

// ---- Its own folder only ---------------------------------------------------------------------------------------
let o = Out(folder: out)
var refusedOutside = false
do { try o.put(Data("x".utf8), "../outside.txt") } catch { refusedOutside = true }
check("nothing is written outside its own folder", refusedOutside && !FileManager.default.fileExists(atPath: out.deletingLastPathComponent().appendingPathComponent("outside.txt").path))
check("the text of a path is named as Tresorit Files names it (SHA-1 of the path)", textName("Take/a.txt") == "text/bd84f1efb7a7cc8043854be09e2d2bffbad2a2ca.txt", textName("Take/a.txt"))

// ---- A first round on battery: everything but text recognition --------------------------------------------
let untouched = boxState()
var state = runRound(settings(recognise: false))
var cat = catalogNow()
check("the first round ends with all read that can be", state.state == "done", state.state)
check("the plain text is read", text("Shared Library/plain.txt")?.contains("wagtailcress4417") == true)
let letter = text("Shared Library/letter.docx") ?? ""
check("the Word file is read, paragraphs, tabs and footer", letter.contains("Dear supplier, the made-up word plovermint2290\nSecond\tline") && letter.contains("Footer of the letter"), letter)
let prices = text("Shared Library/prices.xlsx") ?? ""
check("the Excel file is read: shared words, numbers and words in the cells", prices.contains("larkspurvane3381") && prices.contains("12.5") && prices.contains("written here"), prices)
let slides = text("Shared Library/slides.pptx") ?? ""
check("the PowerPoint file is read, slide 2 before slide 10", slides.range(of: "Second slide")?.lowerBound ?? slides.endIndex < slides.range(of: "Tenth slide")?.lowerBound ?? slides.startIndex && slides.contains("nuthatchfern6602"), slides)
check("the PDF with text is read without recognition", text("Shared Library/notes.pdf")?.contains("kestrelbloom5530") == true && (cat["Shared Library/notes.pdf"]?["n"] == nil))
check("on battery the scan waits for mains power", cat["Shared Library/scan.pdf"]?["st"] as? String == "wait-mains", "\(cat["Shared Library/scan.pdf"] ?? [:])")
check("on battery the pictures wait for mains power", cat["Shared Library/Pictures/label.png"]?["st"] as? String == "wait-mains")
check("a website file is left out, and counted by its kind", cat["Shared Library/site/script.js"]?["st"] as? String == "left-out" && state.left_out["js"] == 1, "\(state.left_out)")
check("nothing of a folder kept out is in the catalog or read", !cat.keys.contains { $0.contains("Kept out") } && text("Shared Library/Kept out/secret.txt") == nil)
check("nothing outside the folders taken is in the catalog", !cat.keys.contains { $0.hasPrefix("Invoices") })
let accented = "Shared Library/Accents/Rela\u{00e7}\u{00e3}o.txt"
check("a name in the decomposed form is in the catalog in the composed form", cat[accented]?["st"] as? String == "ok", "\(cat.keys.filter { $0.contains("Accents") }.map { Array($0.unicodeScalars) })")
for (path, e) in cat where e["st"] as? String == "ok" {
    check("the length of \(path) is the one the engine checks", (e["c"] as? Int) == text(path).map(recordedLength), "\(e["c"] ?? "none") against \(text(path).map(recordedLength) ?? -1)")
}
check("the state counts what waits for mains power", state.wait_mains == 3 && state.read == 6, "read \(state.read), wait \(state.wait_mains)")
check("the made-up Box is exactly as it was after the first round", boxState() == untouched)

// ---- A second round on mains power: the scan and the pictures ------------------------------------------------
let readBefore = filesRead
state = runRound(settings(recognise: true))
cat = catalogNow()
check("on mains only what waited is read: three files", filesRead - readBefore == 3, "\(filesRead - readBefore)")
let scan = text("Shared Library/scan.pdf") ?? ""
check("the scan is read by text recognition, accents and all", scan.contains("Atenção: inspeção da solução") && scan.contains("7731") && scan.contains("año 2026"), scan)
check("the note of the scan says it was read by text recognition, as the engine reads it", (cat["Shared Library/scan.pdf"]?["n"] as? String ?? "").hasPrefix("1 of 1 page(s) read by text recognition"), "\(cat["Shared Library/scan.pdf"]?["n"] ?? "none")")
let label = text("Shared Library/Pictures/label.png") ?? ""
check("a picture with Portuguese and Chinese is read in both", label.contains("atenção") && label.contains("供应协议"), label)
check("a picture with almost no text is left out", cat["Shared Library/Pictures/photo.png"]?["st"] as? String == "little-text" && state.little_text == 1)
check("the made-up Box is exactly as it was after the second round", boxState() == untouched)

// ---- A round with nothing changed reads nothing ----------------------------------------------------------
var readNow = filesRead
state = runRound(settings(recognise: true))
check("a round with nothing changed reads no file", filesRead == readNow && state.state == "done", "\(filesRead - readNow)")

// ---- A move is not read again; what is gone is let go ----------------------------------------------------
try! FileManager.default.createDirectory(at: box.appendingPathComponent("Shared Library/Moved"), withIntermediateDirectories: true)
try! FileManager.default.moveItem(at: box.appendingPathComponent("Shared Library/scan.pdf"), to: box.appendingPathComponent("Shared Library/Moved/scan renamed.pdf"))
let oldName = textName("Shared Library/scan.pdf")
readNow = filesRead
state = runRound(settings(recognise: true))
cat = catalogNow()
check("a file only moved is not read again", filesRead == readNow, "\(filesRead - readNow) read")
check("its text and note follow it to the new place", text("Shared Library/Moved/scan renamed.pdf") == scan && (cat["Shared Library/Moved/scan renamed.pdf"]?["n"] as? String ?? "").contains("text recognition"))
check("the old place leaves the catalog, and its text the reader's folder", cat["Shared Library/scan.pdf"] == nil && !FileManager.default.fileExists(atPath: out.appendingPathComponent(oldName).path))

// ---- A folder that vanishes and comes back costs no second reading ----------------------------------------
let pictures = box.appendingPathComponent("Shared Library/Pictures"), aside = top.appendingPathComponent("aside")
try! FileManager.default.moveItem(at: pictures, to: aside)
state = runRound(settings(recognise: true))
cat = catalogNow()
check("a vanished file leaves the catalog", cat["Shared Library/Pictures/label.png"] == nil)
try! FileManager.default.moveItem(at: aside, to: pictures)
readNow = filesRead
state = runRound(settings(recognise: true))
cat = catalogNow()
check("a file that vanished and came back is not read again, and is in the catalog again with its text", filesRead == readNow && text("Shared Library/Pictures/label.png") == label && cat["Shared Library/Pictures/label.png"]?["st"] as? String == "ok", "\(filesRead - readNow) read")

// ---- A changed file is read again ------------------------------------------------------------------------
put("Shared Library/plain.txt", Data("The made-up word wagtailcress4417 stands in a plain text, now changed with dipperstone9921.".utf8))
_ = runRound(settings(recognise: true))
check("a changed file is read again", text("Shared Library/plain.txt")?.contains("dipperstone9921") == true)

// ---- A round whose time is up ----------------------------------------------------------------------------
put("Shared Library/new one.txt", Data("A newcomer, wrenmoss4410.".utf8))
put("Shared Library/new two.txt", Data("A newcomer, finchglade7781.".utf8))
var clock = Date()
state = runRound(settings(["--for", "1"], recognise: true), now: { clock = clock.addingTimeInterval(0.6); return clock })
check("a round whose time is up stops and says how many wait", state.state == "stopped" && state.to_read >= 1, "\(state.state) \(state.to_read)")
_ = runRound(settings(recognise: true))
check("the next round reads what waited", text("Shared Library/new one.txt") != nil && text("Shared Library/new two.txt") != nil)

// ---- A text is borrowed only while it is still the text of that content (0.2.1) ------------------------------
// A file whose content is already held elsewhere takes its text from there. In one round a place can have its text
// written anew before a later file borrows from it: the later file must get the text of its own content.
let borrow: [(String, String)] = [
    // A changes content and its old content turns up at B, after A: a text of another length, then of the same.
    ("Shared Library/Borrow/A one.txt", "A made-up first text, about the word curlewbrook3318."),
    ("Shared Library/Borrow/C two.txt", "A made-up text of the same length: siskinvale5402."),
    // The same with the new place before the old one.
    ("Shared Library/Borrow/F three.txt", "A made-up text whose new place sorts first: jaybarrow6620."),
    // G changes into the content of H, while G's old content turns up at I.
    ("Shared Library/Borrow/G four.txt", "A made-up text that moves on to a third place: tealridge7051."),
    ("Shared Library/Borrow/H four.txt", "A made-up text held at a place of its own, the word rookhollow8193."),
]
for (path, t) in borrow { put(path, Data(t.utf8)) }
_ = runRound(settings(recognise: true))
let changedInto: [(String, String)] = [
    ("Shared Library/Borrow/A one.txt", "A made-up second text, now longer, about the word ternspinney2276 instead."),
    ("Shared Library/Borrow/C two.txt", "A made-up text of the same length: dunnockfen1937."),
    ("Shared Library/Borrow/F three.txt", "A made-up text that changed at the old place: snipeacre4458."),
    ("Shared Library/Borrow/G four.txt", borrow[4].1),
]
check("the second text of the same length is of the same length", changedInto[1].1.utf16.count == borrow[1].1.utf16.count)
for (path, t) in changedInto { put(path, Data(t.utf8)) }
let newPlaces = [("Shared Library/Borrow/B one.txt", borrow[0].1), ("Shared Library/Borrow/D two.txt", borrow[1].1), ("Shared Library/Borrow/E three.txt", borrow[2].1), ("Shared Library/Borrow/I four.txt", borrow[3].1)]
for (path, t) in newPlaces { put(path, Data(t.utf8)) }
_ = runRound(settings(recognise: true))
cat = catalogNow()
for (path, t) in changedInto + newPlaces {
    check("\(path) holds the text of its own content", text(path) == t, text(path) ?? "no text")
    check("the length of \(path) in the catalog is the length of its text", cat[path]?["c"] as? Int == recordedLength(t), "\(cat[path]?["c"] ?? "none") against \(recordedLength(t))")
}

// ---- The repair, once after the update from an earlier reader (0.2.1) --------------------------------------
// What an earlier reader could leave behind: a text of another length than the catalog gives, and the text of
// another content in place of the right one, of the same length. Read as dictionaries, so that this part also runs
// on a reader without the repair, and fails there.
let repairing: [(String, String)] = [
    ("Shared Library/Repair/kept long.txt", "A made-up text whose copy came out too short: wheatearholt2651."),
    ("Shared Library/Repair/copied.txt", "A made-up text of one length, the word bramblingcove3047."),
    ("Shared Library/Repair/model.txt", "A made-up text of one length, the word hawfinchvales5813."),
]
check("the two texts of one length are of one length", repairing[1].1.utf16.count == repairing[2].1.utf16.count)
for (path, t) in repairing { put(path, Data(t.utf8)) }
_ = runRound(settings(recognise: true))
try! Data("A made-up shorter wrong text.".utf8).write(to: out.appendingPathComponent(textName(repairing[0].0)))
try! Data(repairing[2].1.utf8).write(to: out.appendingPathComponent(textName(repairing[1].0)))
let memoryFile = out.appendingPathComponent("memory.json")
var asLeft = (try! JSONSerialization.jsonObject(with: Data(contentsOf: memoryFile))) as! [String: Any]
asLeft["repair"] = nil
try! JSONSerialization.data(withJSONObject: asLeft).write(to: memoryFile)
func texts() -> [String: Data] {
    let folder = out.appendingPathComponent("text")
    var all: [String: Data] = [:]
    for name in (try? FileManager.default.contentsOfDirectory(atPath: folder.path)) ?? [] { all[name] = try? Data(contentsOf: folder.appendingPathComponent(name)) }
    return all
}
func others(_ all: [String: Data]) -> [String: Data] { all.filter { name, _ in !repairing.prefix(2).contains { "text/" + name == textName($0.0) } } }
let othersBefore = others(texts())
readNow = filesRead
_ = runRound(settings(recognise: true))
let stateNow = (try? JSONSerialization.jsonObject(with: Data(contentsOf: out.appendingPathComponent("state.json")))) as? [String: Any] ?? [:]
check("the repair reads again the two wrong texts and the one they shared a text with, and nothing else", filesRead - readNow == 3, "\(filesRead - readNow) read")
for (path, t) in repairing { check("after the repair \(path) holds its own text", text(path) == t, text(path) ?? "no text") }
check("every other text is left as it was", others(texts()) == othersBefore)
check("the state says the repair is done, with 3 read again and 2 texts changed", stateNow["repair"] as? String == "done" && stateNow["repair_read"] as? Int == 3 && stateNow["repair_changed"] as? Int == 2 && stateNow["repair_left"] as? Int == 0, "\(stateNow)")
let listed = (try? JSONSerialization.jsonObject(with: Data(contentsOf: out.appendingPathComponent("repaired.json")))) as? [String: Any]
check("the two files whose text changed are listed for the engine", (listed?["paths"] as? [String])?.sorted() == [repairing[1].0, repairing[0].0].sorted() && listed?["v"] as? Int == 1, "\(listed ?? [:])")
readNow = filesRead
_ = runRound(settings(recognise: true))
let stateAfter = (try? JSONSerialization.jsonObject(with: Data(contentsOf: out.appendingPathComponent("state.json")))) as? [String: Any] ?? [:]
check("the repair is done once: the round after it reads nothing", filesRead == readNow && stateAfter["repair"] as? String == "", "\(filesRead - readNow) read, \(stateAfter["repair"] ?? "none")")

// ---- Text recognition that does not answer: the file is read again, never marked as holding no text (0.2.2) ---
// The Mac's text recognition fails with an error while macOS prepares it, and while many programs ask at once. An
// earlier reader took that for a picture with almost no text, or a PDF with no text, and kept that verdict for good.
let realRecognition = askRecognition
struct NoAnswer: Error {}
askRecognition = { _, _ in throw NoAnswer() }
let silent = ["Shared Library/No answer/report.pdf", "Shared Library/No answer/note.png"]
put(silent[0], pdf(scan: picture(["Inspection report number 4126"])))
put(silent[1], png(picture(["Delivery note number 7390"])))
readNow = filesRead
_ = runRound(settings(recognise: true))
cat = catalogNow()
for path in silent {
    let st = cat[path]?["st"] as? String ?? "none"
    check("\(path): a recognition that does not answer leaves no lasting verdict and no text", st != "ok" && st != "little-text" && st != "empty" && text(path) == nil, "\(st), \(text(path) ?? "no text")")
}
readNow = filesRead
_ = runRound(settings(recognise: true))
check("the round after reads the two files again", filesRead - readNow == 2, "\(filesRead - readNow) read")
// A file the repair is to read again keeps its text while the recognition does not answer, and stays on the list.
asLeft = (try! JSONSerialization.jsonObject(with: Data(contentsOf: memoryFile))) as! [String: Any]
asLeft["repair"] = ["pending": ["Shared Library/Moved/scan renamed.pdf"], "read": 0, "changed": 0, "changedPaths": [String]()]
try! JSONSerialization.data(withJSONObject: asLeft).write(to: memoryFile)
let scanHeld = text("Shared Library/Moved/scan renamed.pdf")
_ = runRound(settings(recognise: true))
cat = catalogNow()
var stateSilent = (try? JSONSerialization.jsonObject(with: Data(contentsOf: out.appendingPathComponent("state.json")))) as? [String: Any] ?? [:]
check("a file read again by the repair keeps its text while the recognition does not answer", cat["Shared Library/Moved/scan renamed.pdf"]?["st"] as? String == "ok" && text("Shared Library/Moved/scan renamed.pdf") == scanHeld && scanHeld != nil, "\(cat["Shared Library/Moved/scan renamed.pdf"]?["st"] ?? "none")")
check("and it stays on the repair's list", stateSilent["repair"] as? String == "under way" && stateSilent["repair_left"] as? Int == 1, "\(stateSilent)")
askRecognition = realRecognition
_ = runRound(settings(recognise: true))
cat = catalogNow()
check("once the recognition answers, the scan is read", (text(silent[0]) ?? "").contains("4126") && cat[silent[0]]?["st"] as? String == "ok", text(silent[0]) ?? "no text")
check("and the picture", (text(silent[1]) ?? "").contains("7390") && cat[silent[1]]?["st"] as? String == "ok", text(silent[1]) ?? "no text")
stateSilent = (try? JSONSerialization.jsonObject(with: Data(contentsOf: out.appendingPathComponent("state.json")))) as? [String: Any] ?? [:]
check("and the repair is done, the scan's text unchanged", stateSilent["repair"] as? String == "done" && stateSilent["repair_left"] as? Int == 0 && text("Shared Library/Moved/scan renamed.pdf") == scanHeld, "\(stateSilent)")

// ---- Once after the update, the files marked as holding no text are read again (0.2.2) ------------------------
// What an earlier reader could leave behind: a scan and a picture marked for good as holding no text, because the
// recognition did not answer. Planted in the memory as dictionaries, so that this part also runs on a reader without
// that second look, and fails there.
let marked = ["Shared Library/Marked/order.png": "Order of supply for the made-up warehouse, number 5528", "Shared Library/Marked/packing.pdf": "Packing list number 6614"]
put("Shared Library/Marked/order.png", png(picture([marked["Shared Library/Marked/order.png"]!])))
put("Shared Library/Marked/packing.pdf", pdf(scan: picture([marked["Shared Library/Marked/packing.pdf"]!])))
put("Shared Library/Marked/blank.png", png(picture(["hm"], size: 30)))
_ = runRound(settings(recognise: true))
check("the two made-up files are read first", marked.keys.allSatisfy { text($0) != nil })
asLeft = (try! JSONSerialization.jsonObject(with: Data(contentsOf: memoryFile))) as! [String: Any]
var files = asLeft["files"] as! [String: [String: Any]]
files["Shared Library/Marked/order.png"]?["st"] = "little-text"
files["Shared Library/Marked/packing.pdf"]?["st"] = "empty"
for path in marked.keys {
    files[path]?["c"] = 0; files[path]?["n"] = ""; files[path]?["pg"] = nil; files[path]?["tr"] = nil
    try? FileManager.default.removeItem(at: out.appendingPathComponent(textName(path)))
}
asLeft["files"] = files
asLeft["recheck"] = nil
asLeft["repair"] = ["pending": [String](), "read": 0, "changed": 0, "changedPaths": [String]()]
try! JSONSerialization.data(withJSONObject: asLeft).write(to: memoryFile)
// Since 0.2.3 the look after an update takes every PDF, picture and Pages file that was read, those among them.
let markedNow = files.filter { ["ok", "little-text", "empty"].contains($0.value["st"] as? String ?? "") && [.pdf, .picture, .pages].contains(kind($0.key)) }.keys.sorted()
check("the files marked as holding no text are among those to look at again", markedNow.count >= 4 && marked.keys.allSatisfy(markedNow.contains), "\(markedNow)")
readNow = filesRead
_ = runRound(settings(recognise: true))
cat = catalogNow()
let stateMarked = (try? JSONSerialization.jsonObject(with: Data(contentsOf: out.appendingPathComponent("state.json")))) as? [String: Any] ?? [:]
check("once after the update, every PDF and picture read is read again, and nothing else", filesRead - readNow == markedNow.count, "\(filesRead - readNow) read of \(markedNow.count)")
for (path, t) in marked { check("\(path) holds its text again", (text(path) ?? "").contains(t.suffix(4)) && cat[path]?["st"] as? String == "ok", text(path) ?? "no text") }
check("a picture with almost no text is still left out", cat["Shared Library/Marked/blank.png"]?["st"] as? String == "little-text", "\(cat["Shared Library/Marked/blank.png"]?["st"] ?? "none")")
check("the state counts it as the repair: all read again, 2 with another text", stateMarked["repair"] as? String == "done" && stateMarked["repair_read"] as? Int == markedNow.count && stateMarked["repair_changed"] as? Int == 2 && stateMarked["repair_left"] as? Int == 0, "\(stateMarked)")
let listedMarked = (try? JSONSerialization.jsonObject(with: Data(contentsOf: out.appendingPathComponent("repaired.json")))) as? [String: Any]
check("the two files whose text came back are listed for the engine", (listedMarked?["paths"] as? [String])?.sorted() == marked.keys.sorted(), "\(listedMarked ?? [:])")
readNow = filesRead
_ = runRound(settings(recognise: true))
check("this second look is done once: the round after it reads nothing", filesRead == readNow, "\(filesRead - readNow) read")

// ---- A picture too small for the Mac's text recognition holds no text (0.2.3) --------------------------------
// The recognition refuses every picture with a side of 2 pixels or less, each time it is asked: such a picture was
// read again at every round, for ever. It is a picture with almost no text, and the recognition is not asked.
func stateFile() -> [String: Any] { (try? JSONSerialization.jsonObject(with: Data(contentsOf: out.appendingPathComponent("state.json")))) as? [String: Any] ?? [:] }
func memoryNow() -> [String: Any] { (try! JSONSerialization.jsonObject(with: Data(contentsOf: memoryFile))) as! [String: Any] }
func plant(_ memory: [String: Any]) { try! JSONSerialization.data(withJSONObject: memory).write(to: memoryFile) }
func st(_ path: String) -> String { cat[path]?["st"] as? String ?? "none" }
/// A made-up picture of the size given in pixels, half black and half white.
func tile(_ w: Int, _ h: Int) -> CGImage {
    let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    c.setFillColor(gray: 1, alpha: 1); c.fill(CGRect(x: 0, y: 0, width: w, height: h))
    c.setFillColor(gray: 0, alpha: 1); c.fill(CGRect(x: 0, y: 0, width: max(1, w / 2), height: h))
    return c.makeImage()!
}
for (w, h, answers) in [(2, 2, false), (2, 300, false), (300, 2, false), (3, 3, true)] {
    var answered = true
    let r = VNRecognizeTextRequest()
    r.recognitionLevel = .accurate; r.recognitionLanguages = latinLanguages
    do { try realRecognition(tile(w, h), r) } catch { answered = false }
    check("the Mac's own text recognition \(answers ? "answers for" : "refuses") a picture of \(w) by \(h) pixels", answered == answers)
}
put("Shared Library/Tiny/tile.png", png(tile(2, 2)))
_ = runRound(settings(recognise: false))
cat = catalogNow()
check("a picture of 2 by 2 pixels is known to hold no text at its first round, on battery too", st("Shared Library/Tiny/tile.png") == "little-text", st("Shared Library/Tiny/tile.png"))
var asked = 0
askRecognition = { image, request in asked += 1; try realRecognition(image, request) }
put("Shared Library/Tiny/line.png", png(tile(2, 300)))
put("Shared Library/Tiny/bar.png", png(tile(300, 2)))
_ = runRound(settings(recognise: true))
cat = catalogNow()
check("a picture with one side of 2 pixels as well, and the recognition is not asked", ["line.png", "bar.png", "tile.png"].allSatisfy { st("Shared Library/Tiny/" + $0) == "little-text" } && asked == 0, "\(st("Shared Library/Tiny/line.png")), \(st("Shared Library/Tiny/bar.png")), asked \(asked) time(s)")
put("Shared Library/Tiny/three.png", png(tile(3, 3)))
_ = runRound(settings(recognise: true))
cat = catalogNow()
check("a picture of 3 by 3 pixels goes to the recognition as before", st("Shared Library/Tiny/three.png") == "little-text" && asked > 0, "\(st("Shared Library/Tiny/three.png")), asked \(asked) time(s)")
asked = 0
let thin = NSMutableData()
var thinBox = CGRect(x: 0, y: 0, width: 900, height: 0.5)
let thinPage = CGContext(consumer: CGDataConsumer(data: thin as CFMutableData)!, mediaBox: &thinBox, nil)!
thinPage.beginPDFPage(nil); thinPage.fill(CGRect(x: 0, y: 0, width: 300, height: 0.5)); thinPage.endPDFPage(); thinPage.closePDF()
put("Shared Library/Tiny/thin.pdf", thin as Data)
_ = runRound(settings(recognise: true))
cat = catalogNow()
check("a page of a PDF that is that small counts the same way: no text, and the recognition is not asked", st("Shared Library/Tiny/thin.pdf") == "empty" && asked == 0, "\(st("Shared Library/Tiny/thin.pdf")), asked \(asked) time(s)")
askRecognition = realRecognition

// ---- The real reason: a file met on battery whose recognition then does not answer (0.2.3) -------------------
// A file on the repair's list that got no answer kept its earlier record, also one that only said that it waits for
// mains power: on mains power it went on saying so, and counted as waiting for ever.
let met = "Shared Library/Reason/met on battery.png"
put(met, png(picture(["Goods received note, number 3347, for the warehouse"])))
_ = runRound(settings(recognise: false))
cat = catalogNow()
check("a picture first met on battery waits for mains power", st(met) == "wait-mains", st(met))
var memoryDict = memoryNow()
memoryDict["repair"] = ["pending": [met], "read": 0, "changed": 0, "changedPaths": [String]()]
plant(memoryDict)
askRecognition = { _, _ in throw NoAnswer() }
_ = runRound(settings(recognise: true))
cat = catalogNow()
func why(_ path: String) -> String { (memoryNow()["files"] as? [String: [String: Any]])?[path]?["why"] as? String ?? "none" }
check("on mains, when the recognition does not answer, its record says so, and no longer that it waits for mains power", st(met) == "try-again" && why(met).contains("did not answer"), "\(st(met)): \(why(met))")
check("it is not counted as waiting for mains power, and stays on the repair's list", stateFile()["wait_mains"] as? Int == 0 && stateFile()["repair_left"] as? Int == 1, "\(stateFile())")
askRecognition = realRecognition
_ = runRound(settings(recognise: true))
cat = catalogNow()
check("once the recognition answers, it is read and the repair is done", st(met) == "ok" && (text(met) ?? "").contains("3347") && stateFile()["repair"] as? String == "done", "\(st(met)), \(stateFile())")

// ---- A limit on the tries: a file that never answers, while others do, is set aside (0.2.3) ------------------
var silentPictures = Set<String>()
func sized(_ i: CGImage) -> String { "\(i.width)x\(i.height)" }
let onlySome: (CGImage, VNRecognizeTextRequest) throws -> Void = { image, request in
    if silentPictures.contains(sized(image)) { throw NoAnswer() }
    try realRecognition(image, request)
}
func round() { _ = runRound(settings(recognise: true)); cat = catalogNow() }
var newcomers = 0
/// A new picture for the recognition to answer for in the next round.
func newcomer() { newcomers += 1; put("Shared Library/Never/newcomer \(newcomers).png", png(picture(["Newcomer number \(newcomers), a made-up delivery of drums"]))) }
func stuckNow() -> [String: String] {
    var all: [String: String] = [:]
    for e in stateFile()["stuck_examples"] as? [[String: Any]] ?? [] { all[e["path"] as? String ?? ""] = e["why"] as? String ?? "" }
    return all
}
let never = "Shared Library/Never/never answers.png", held = "Shared Library/Never/held text.png"
let heldPicture = picture(["Held text of a made-up picture, number 2284", "with a second line", "and a third"], size: 50)
let neverPicture = picture(["A made-up picture that gets no answer, number 6190", "two", "three", "four", "five"], size: 50)
put(held, png(heldPicture))
round()
let heldText = text(held)
check("the picture with a text to keep is read first", st(held) == "ok" && (heldText ?? "").contains("2284"), heldText ?? "no text")
put(never, png(neverPicture))
silentPictures = [sized(neverPicture), sized(heldPicture)]
askRecognition = { _, _ in throw NoAnswer() }
round()
memoryDict = memoryNow()
memoryDict["repair"] = ["pending": [never, held], "read": 0, "changed": 0, "changedPaths": [String]()]
plant(memoryDict)
for _ in 1...5 { newcomer(); round() }
check("while the recognition answers for nothing, no file is set aside, in however many rounds", st(never) == "try-again" && stateFile()["repair_left"] as? Int == 2 && (1...5).allSatisfy { st("Shared Library/Never/newcomer \($0).png") == "try-again" }, "\(st(never)), \(stateFile())")
check("the state counts the files that got no answer and names the first five, each with its reason", stateFile()["stuck"] as? Int == 7 && stuckNow().count == 5 && stuckNow().values.allSatisfy { $0.contains("did not answer") }, "\(stateFile()["stuck"] ?? "none"), \(stuckNow())")
askRecognition = onlySome
for _ in 1...2 { newcomer(); round() }
check("after two rounds in which it answered for others, both are still read at every round", st(never) == "try-again" && st(held) == "ok" && stateFile()["repair_left"] as? Int == 2 && stateFile()["repair"] as? String == "under way", "\(st(never)), \(stateFile())")
for _ in 1...3 { round() }
check("a round in which nothing else was asked does not count", st(never) == "try-again" && stateFile()["repair_left"] as? Int == 2, "\(st(never)), \(stateFile())")
newcomer(); round()
check("after the third it is set aside for good, with its reason, and counts as not read", st(never) == "no-answer" && why(never).contains("did not answer") && text(never) == nil, "\(st(never)): \(why(never))")
check("the repair is done, nothing waits", stateFile()["repair"] as? String == "done" && stateFile()["repair_left"] as? Int == 0 && stateFile()["to_read"] as? Int == 0 && stateFile()["wait_mains"] as? Int == 0, "\(stateFile())")
check("a file whose text is held keeps it, and leaves the list too", st(held) == "ok" && text(held) == heldText && heldText != nil, "\(st(held)), \(text(held) ?? "no text")")
check("the state names both", stuckNow().keys.sorted() == [held, never].sorted(), "\(stuckNow())")
readNow = filesRead
round()
check("neither is read again while it does not change", filesRead == readNow, "\(filesRead - readNow) read")
put("Shared Library/Never/copy of it.png", png(neverPicture))
readNow = filesRead
round()
check("a copy of the same content takes the same verdict without being read", st("Shared Library/Never/copy of it.png") == "no-answer" && filesRead == readNow, "\(st("Shared Library/Never/copy of it.png")), \(filesRead - readNow) read")
// After a later update of the reader all of them are tried once more.
silentPictures = []
memoryDict = memoryNow()
memoryDict["reader"] = "0.0.1"
plant(memoryDict)
readNow = filesRead
round()
check("after an update of the reader they are read again (the copy takes the text of the other), and nothing else", filesRead - readNow == 2 && st(never) == "ok" && (text(never) ?? "").contains("6190") && st("Shared Library/Never/copy of it.png") == "ok" && text(held) == heldText, "\(filesRead - readNow) read, \(st(never))")
check("and no file is named as one without an answer", stateFile()["stuck"] as? Int == 0 && stuckNow().isEmpty, "\(stuckNow())")
// A file set aside is read again when it changes, and the count begins anew for its new content.
let changing = "Shared Library/Never/changing.png"
let first = picture(["A first content, no answer", "2", "3", "4", "5", "6"], size: 50), second = picture(["A second content, number 8851, answered for"], size: 50)
silentPictures = [sized(first)]
put(changing, png(first))
for _ in 1...3 { newcomer(); round() }
check("a file that is on no list is set aside as well", st(changing) == "no-answer", st(changing))
put(changing, png(second))
round()
check("and is read again when it changes", st(changing) == "ok" && (text(changing) ?? "").contains("8851"), "\(st(changing))")
askRecognition = realRecognition

// ---- On battery a file on the repair's list keeps what is held of it (0.2.3) ----------------------------------
let scanKept = "Shared Library/Moved/scan renamed.pdf", photo = "Shared Library/Pictures/photo.png"
memoryDict = memoryNow()
memoryDict["repair"] = ["pending": [scanKept, photo, "Shared Library/notes.pdf"], "read": 0, "changed": 0, "changedPaths": [String]()]
plant(memoryDict)
let keptText = text(scanKept)
_ = runRound(settings(recognise: false))
cat = catalogNow()
check("on battery a scan the repair is to read again keeps its text", st(scanKept) == "ok" && text(scanKept) == keptText && keptText != nil, st(scanKept))
check("and a picture its verdict", st(photo) == "little-text", st(photo))
check("both stay on the list and wait for nothing in the count; a PDF with its text in it is read at once", stateFile()["repair_left"] as? Int == 2 && stateFile()["repair_read"] as? Int == 1 && stateFile()["wait_mains"] as? Int == 0, "\(stateFile())")
readNow = filesRead
_ = runRound(settings(recognise: false))
check("the next round on battery does not open them again", filesRead == readNow, "\(filesRead - readNow) read")
round()
check("on mains they are read and the repair is done", filesRead - readNow == 2 && stateFile()["repair"] as? String == "done" && text(scanKept) == keptText, "\(filesRead - readNow) read, \(stateFile())")

// ---- The finder of text boxes that does not answer: Chinese lines are never dropped quietly (0.2.3) -----------
let twoScripts = "Shared Library/Two scripts/supply note.png"
put(twoScripts, png(picture(["Contrato de fornecimento para o armazém, número 9034", "供应协议 合同编号"])))
let realFinder = askTextBoxes
askTextBoxes = { _, _ in throw NoAnswer() }
round()
check("a picture whose text boxes could not be looked for is not taken as read", st(twoScripts) == "try-again" && text(twoScripts) == nil, "\(st(twoScripts)): \(text(twoScripts) ?? "no text")")
check("and is named with its reason", (stuckNow()[twoScripts] ?? "").contains("did not answer"), "\(stuckNow())")
askTextBoxes = realFinder
round()
check("once the finder answers, it is read with its Chinese lines", st(twoScripts) == "ok" && (text(twoScripts) ?? "").contains("9034") && (text(twoScripts) ?? "").contains("供应协议"), text(twoScripts) ?? "no text")

// ---- Once after the update, every PDF, picture and Pages file is read again (0.2.3) --------------------------
// What an earlier reader could leave behind without a word: a page of a scan taken for an empty page, and Chinese
// lines not looked for, because the Mac's text recognition did not answer. For some the record shows it, for others
// nothing does. Planted as such a reader would have left it.
func pdf(pages: [(text: String?, scan: CGImage?)]) -> Data {
    let data = NSMutableData()
    var area = CGRect(x: 0, y: 0, width: 595, height: 842)
    let ctx = CGContext(consumer: CGDataConsumer(data: data as CFMutableData)!, mediaBox: &area, nil)!
    for p in pages {
        ctx.beginPDFPage(nil)
        if let t = p.text {
            NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
            (t as NSString).draw(in: NSRect(x: 50, y: 400, width: 500, height: 400), withAttributes: [.font: NSFont.systemFont(ofSize: 14)])
            NSGraphicsContext.current = nil
        }
        if let s = p.scan { ctx.draw(s, in: CGRect(x: 30, y: 500, width: 535, height: 535 * Double(s.height) / Double(s.width))) }
        ctx.endPDFPage()
    }
    ctx.closePDF()
    return data as Data
}
let part = "Shared Library/In part/two pages.pdf", mixed = "Shared Library/In part/letter with a scan.pdf", onlyChinese = "Shared Library/In part/chinese.png"
put(part, pdf(pages: [(nil, picture(["First page of a made-up scan, number 4471"])), (nil, picture(["Second page of a made-up scan, number 5582"]))]))
put(mixed, pdf(pages: [("A made-up letter with its text in it, number 6693.", nil), (nil, picture(["The signed page of the letter, number 7704"]))]))
put(onlyChinese, png(picture(["供应协议合同编号货物运输保险条款", "质量检验报告化学品安全技术说明书"], size: 50)))
round()
let whole = [part: text(part), mixed: text(mixed), onlyChinese: text(onlyChinese), twoScripts: text(twoScripts)]
check("the made-up files are read whole first", (whole[part]!!).contains("5582") && (whole[mixed]!!).contains("7704") && letters(whole[onlyChinese]!!) >= 20, "\(whole)")
memoryDict = memoryNow()
files = memoryDict["files"] as! [String: [String: Any]]
func leave(_ path: String, _ t: String?, _ note: String) {
    files[path]?["st"] = t == nil ? "little-text" : "ok"; files[path]?["c"] = (t ?? "").utf16.count; files[path]?["n"] = note
    if let t { try! Data(t.utf8).write(to: out.appendingPathComponent(textName(path))) } else { try? FileManager.default.removeItem(at: out.appendingPathComponent(textName(path))) }
}
leave(part, "First page of a made-up scan, number 4471", recognitionNote(read: 1, of: 2, beyond: 0))
leave(mixed, "A made-up letter with its text in it, number 6693.", "")
leave(twoScripts, "Contrato de fornecimento para o armazém, número 9034", recognitionNote(read: 1, of: 1, beyond: 0))
leave(onlyChinese, nil, "")
memoryDict["files"] = files
memoryDict["recheck"] = 1
memoryDict["repair"] = ["pending": [String](), "read": 4615, "changed": 1102, "changedPaths": [marked.keys.sorted()[0]]]
plant(memoryDict)
let toLookAt = files.filter { ["ok", "little-text", "empty"].contains($0.value["st"] as? String ?? "") && [.pdf, .picture, .pages].contains(kind($0.key)) }.count
put("Shared Library/In part/a newcomer.png", png(picture(["A newcomer while the look is under way, number 8815"])))
_ = runRound(settings(recognise: false))
check("while they wait for mains power, what is held of them stays in the catalog", catalogNow()[part]?["st"] as? String == "ok" && text(part) == "First page of a made-up scan, number 4471")
// A round whose time is up soon: the newcomer goes before the files that are only looked at again.
var looks = Date()
readNow = filesRead
_ = runRound(settings(["--for", "10"], recognise: true), now: { if filesRead > readNow { looks = looks.addingTimeInterval(20) }; return looks })
cat = catalogNow()
check("a new file is read before those that are read again", st("Shared Library/In part/a newcomer.png") == "ok" && filesRead - readNow == 1, "\(st("Shared Library/In part/a newcomer.png")), \(filesRead - readNow) read")
round()
for (path, t) in whole { check("\(path) is whole again", text(path) == t && st(path) == "ok", text(path) ?? "no text") }
check("every PDF and picture is read again, counted from the start of this look, and 4 came out with another text", stateFile()["repair"] as? String == "done" && stateFile()["repair_read"] as? Int == toLookAt && stateFile()["repair_changed"] as? Int == 4, "\(toLookAt): \(stateFile())")
let listedWhole = ((try? JSONSerialization.jsonObject(with: Data(contentsOf: out.appendingPathComponent("repaired.json")))) as? [String: Any])?["paths"] as? [String] ?? []
check("the four are listed for the engine, beside those listed before", listedWhole.sorted() == (Array(whole.keys) + [marked.keys.sorted()[0]]).sorted(), "\(listedWhole)")
readNow = filesRead
round()
check("this look is done once", filesRead == readNow, "\(filesRead - readNow) read")

// ---- Box Drive there, but showing no file at all (0.2.3) -----------------------------------------------------------
// Signed out, Box Drive can show its folder with nothing in it: what was read is held for as long as its texts are
// kept, two days, and let go only then.
let catalogFull = try? Data(contentsOf: out.appendingPathComponent("catalog.json"))
let textsFull = texts()
let shown = box.appendingPathComponent("Shared Library"), hidden = top.appendingPathComponent("hidden")
try! FileManager.default.moveItem(at: shown, to: hidden)
let emptiedAt = Date()
func emptyRound(after hours: Double) -> RoundState { runRound(settings(recognise: true), now: { emptiedAt.addingTimeInterval(hours * 3600) }) }
func catalogKept() -> Bool { (try? Data(contentsOf: out.appendingPathComponent("catalog.json"))) == catalogFull && texts() == textsFull }
state = emptyRound(after: 0)
check("a Box Drive that shows no file lets nothing go", state.state == "empty" && catalogKept(), state.state)
check("the state says why, and until when", state.why.contains("shows no file") && (stateFile()["held_until_ms"] as? Double ?? 0) == ((emptiedAt.timeIntervalSince1970 + 2 * 24 * 3600) * 1000), "\(stateFile())")
state = emptyRound(after: 47)
check("nor after 47 hours", state.state == "empty" && catalogKept(), state.state)
try! FileManager.default.moveItem(at: hidden, to: shown)
readNow = filesRead
state = emptyRound(after: 47.5)
check("when the files are back nothing is read again", state.state == "done" && filesRead == readNow && catalogKept(), "\(state.state), \(filesRead - readNow) read")
try! FileManager.default.moveItem(at: shown, to: hidden)
state = emptyRound(after: 60)
check("the two days begin anew the next time", state.state == "empty" && catalogKept(), state.state)
state = emptyRound(after: 60 + 49)
check("after two days with no file they are let go", state.state == "done" && catalogNow().isEmpty, state.state)
try! FileManager.default.moveItem(at: hidden, to: shown)
readNow = filesRead
state = emptyRound(after: 60 + 50)
check("and taken up again without being read when they come back", catalogKept() && filesRead == readNow, "\(filesRead - readNow) read")

// ---- Box Drive not there -------------------------------------------------------------------------------------
let catalogBefore = try? Data(contentsOf: out.appendingPathComponent("catalog.json"))
var gone = settings(recognise: true)
gone.root = top.appendingPathComponent("No-Box")
state = runRound(gone)
check("without Box Drive's folder the round says so and lets nothing go", state.state == "no-box" && (try? Data(contentsOf: out.appendingPathComponent("catalog.json"))) == catalogBefore, state.state)

print(failed == 0 ? "All checks of the reader \(readerVersion) passed (\(passed) checks)." : "\(failed) of \(passed + failed) checks of the reader FAILED.")
exit(failed == 0 ? 0 : 1)
