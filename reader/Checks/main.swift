// The checks of the reader, on made-up files only, in a folder under work/ that stands in for Box Drive. The
// made-up scans and pictures are drawn here. Nothing of Box Drive itself is read.
//   reader-checks <an empty folder under work/>
import AppKit
import Compression
import CryptoKit
import Foundation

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

// ---- Box Drive not there -------------------------------------------------------------------------------------
let catalogBefore = try? Data(contentsOf: out.appendingPathComponent("catalog.json"))
var gone = settings(recognise: true)
gone.root = top.appendingPathComponent("No-Box")
state = runRound(gone)
check("without Box Drive's folder the round says so and lets nothing go", state.state == "no-box" && (try? Data(contentsOf: out.appendingPathComponent("catalog.json"))) == catalogBefore, state.state)

print(failed == 0 ? "All checks of the reader \(readerVersion) passed (\(passed) checks)." : "\(failed) of \(passed + failed) checks of the reader FAILED.")
exit(failed == 0 ? 0 : 1)
