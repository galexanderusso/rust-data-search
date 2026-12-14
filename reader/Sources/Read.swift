// The reading itself, with Apple's own parts: PDFKit for PDFs, Vision for the text of scans and pictures, AppKit
// for old Word and RTF, and the zip and XML reading of Core.swift for Word, Excel, PowerPoint and Pages of
// today. Every file is opened for reading only.
import AppKit
import Foundation
import ImageIO
import PDFKit
import Vision

/// What came out of one file.
struct Reading {
    var st = "ok"
    var why = ""
    var text = ""
    var note = ""
    var pages: Int?
    var partial = false
}

/// The power: whether text may be recognised now. A file the engine's tests name stands in for the Mac's power,
/// as for the engine (DATASEARCH_POWER_FILE: "battery" or "battery 40%" is on its battery, anything else mains).
func onMains() -> Bool {
    if let file = ProcessInfo.processInfo.environment["DATASEARCH_POWER_FILE"], !file.trimmingCharacters(in: .whitespaces).isEmpty {
        let said = (try? String(contentsOfFile: file.trimmingCharacters(in: .whitespaces), encoding: .utf8)) ?? ""
        return said.split(whereSeparator: \.isWhitespace).first != "battery"
    }
    return Power.onMains()
}

// ---- Text recognition ------------------------------------------------------------------------------------------

/// The languages read first: their accents come out right only when Chinese is not first in the list.
let latinLanguages = ["pt-BR", "es-ES", "en-US"]
/// Read only where text was left unread by the first reading.
let chineseLanguages = ["zh-Hans", "zh-Hant", "en-US"]

private func recognise(_ image: CGImage, _ languages: [String]) -> [VNRecognizedTextObservation] {
    let r = VNRecognizeTextRequest()
    r.recognitionLevel = .accurate
    r.recognitionLanguages = languages
    r.usesLanguageCorrection = true
    do { try VNImageRequestHandler(cgImage: image, options: [:]).perform([r]) } catch { return [] }
    return r.results ?? []
}

/// The text of one picture. Vision reads Portuguese, Spanish and English with their accents only when Chinese
/// is not first in its list, and reads no Chinese when it is not. So the picture is read first in those three,
/// and Apple's quick finder of text boxes then says whether any text was left unread: only then is it read again
/// with Chinese first, and the lines that hold Chinese are added.
func textOfPicture(_ image: CGImage) -> String {
    let latin = recognise(image, latinLanguages)
    var lines = latin.compactMap { $0.topCandidates(1).first?.string }
    let boxes = VNDetectTextRectanglesRequest()
    try? VNImageRequestHandler(cgImage: image, options: [:]).perform([boxes])
    let read = latin.map { $0.boundingBox.insetBy(dx: -0.01, dy: -0.01) }
    let unread = (boxes.results ?? []).filter { box in !read.contains { $0.contains(CGPoint(x: box.boundingBox.midX, y: box.boundingBox.midY)) } }
    if !unread.isEmpty {
        let chinese = recognise(image, chineseLanguages).compactMap { $0.topCandidates(1).first?.string }.filter { $0.unicodeScalars.contains(where: isChinese) }
        lines += chinese
    }
    return lines.joined(separator: "\n")
}

/// The pictures in one picture file: one, or each page of a TIFF of several pages.
func picturesIn(_ url: URL) -> [CGImage]? {
    guard let source = CGImageSourceCreateWithURL(url as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary) else { return nil }
    let n = CGImageSourceGetCount(source)
    return (0..<min(n, mostRecognisedPages)).compactMap { CGImageSourceCreateImageAtIndex(source, $0, nil) }
}

func readPicture(_ url: URL, recognise: Bool) -> Reading {
    guard recognise else { return Reading(st: "wait-mains", why: "a picture: its text is recognised on mains power only") }
    guard let pictures = picturesIn(url), !pictures.isEmpty else { return Reading(st: "damaged", why: "the picture cannot be opened") }
    let text = pictures.map(textOfPicture).filter { !$0.isEmpty }.joined(separator: "\n\n")
    if letters(text) < leastLettersOfAPicture {
        return Reading(st: "little-text", why: "a picture with almost no text in it")
    }
    return Reading(text: text, note: recognitionNote(read: pictures.count, of: pictures.count, beyond: 0), pages: pictures.count)
}

/// A page of a PDF as a picture, about 2,000 points along its longer side.
private func picture(of page: PDFPage) -> CGImage? {
    let bounds = page.bounds(for: .mediaBox)
    guard bounds.width > 0, bounds.height > 0 else { return nil }
    let scale = min(4, 2000 / max(bounds.width, bounds.height))
    let size = NSSize(width: bounds.width * scale, height: bounds.height * scale)
    return page.thumbnail(of: size, for: .mediaBox).cgImage(forProposedRect: nil, context: nil, hints: nil)
}

// ---- PDF -------------------------------------------------------------------------------------------------------

func readPDF(_ document: PDFDocument?, recognise: Bool) -> Reading {
    guard let doc = document else { return Reading(st: "damaged", why: "the PDF cannot be opened") }
    if doc.isLocked { return Reading(st: "password", why: "the PDF is protected by a password") }
    let count = doc.pageCount
    var texts = [String](repeating: "", count: count)
    var scanned: [Int] = []
    for i in 0..<count {
        guard let page = doc.page(at: i) else { continue }
        let t = page.string ?? ""
        if letters(t) < leastLettersOfAPage { scanned.append(i) } else { texts[i] = t }
    }
    var note = ""
    if !scanned.isEmpty {
        guard recognise else { return Reading(st: "wait-mains", why: "\(scanned.count) scanned page(s): their text is recognised on mains power only", pages: count) }
        var read = 0
        for i in scanned.prefix(mostRecognisedPages) {
            guard let page = doc.page(at: i), let image = picture(of: page) else { continue }
            let t = textOfPicture(image)
            if !t.isEmpty { texts[i] = t; read += 1 }
        }
        if read > 0 {
            note = recognitionNote(read: read, of: count, beyond: max(0, scanned.count - mostRecognisedPages))
        }
    }
    let text = texts.filter { !$0.isEmpty }.joined(separator: "\n\n")
    if letters(text) == 0 { return Reading(st: "empty", why: "no text was found in it", pages: count) }
    return Reading(text: text, note: note, pages: count, partial: scanned.count > mostRecognisedPages)
}

// ---- The other kinds -------------------------------------------------------------------------------------------

func readAttributed(_ url: URL, _ type: NSAttributedString.DocumentType) -> Reading {
    // The kind is named, never guessed: a file is never read as a web page, which could reach outside.
    guard let s = try? NSAttributedString(url: url, options: [.documentType: type], documentAttributes: nil) else {
        return Reading(st: "damaged", why: "the document cannot be opened")
    }
    return Reading(text: s.string)
}

func readPlain(_ url: URL) -> Reading {
    guard let data = try? Data(contentsOf: url) else { return Reading(st: "damaged", why: "the file cannot be read") }
    let text = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .windowsCP1252) ?? ""
    return Reading(text: text)
}

func readZipped(_ url: URL, _ k: Kind, recognise: Bool) -> Reading {
    guard let data = try? Data(contentsOf: url, options: [.alwaysMapped]), let zip = Zip(data) else {
        return Reading(st: "damaged", why: "the document cannot be opened")
    }
    switch k {
    case .word: return wordText(zip).map { Reading(text: $0) } ?? Reading(st: "damaged", why: "no text part was found in the Word document")
    case .excel: return excelText(zip).map { Reading(text: $0) } ?? Reading(st: "damaged", why: "no workbook was found in the Excel file")
    case .powerpoint: return powerpointText(zip).map { Reading(text: $0) } ?? Reading(st: "damaged", why: "no slide was found in the PowerPoint file")
    default:
        // Pages keeps a picture of the document inside each file: a PDF of every page in older files, a
        // picture of the first page in newer ones.
        if let pdf = zip.part("QuickLook/Preview.pdf") { return readPDF(PDFDocument(data: pdf), recognise: recognise) }
        for name in ["preview.jpg", "QuickLook/Thumbnail.jpg"] {
            guard let jpg = zip.part(name), let source = CGImageSourceCreateWithData(jpg as CFData, nil), let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { continue }
            guard recognise else { return Reading(st: "wait-mains", why: "a Pages document: its picture is read on mains power only") }
            let t = textOfPicture(image)
            if letters(t) == 0 { return Reading(st: "empty", why: "no text was found in the picture Pages keeps of it") }
            return Reading(text: t, note: recognitionNote(read: 1, of: 1, beyond: 0) + "; only the first page, from the picture Pages keeps of it", pages: 1, partial: true)
        }
        return Reading(st: "damaged", why: "no picture of the document was found in the Pages file")
    }
}

/// The largest file read: anything larger is counted and left.
let largestFile: Int64 = 250 << 20

/// How many files were read in this run of the program (for its checks: a moved file is not read again).
var filesRead = 0

func read(_ url: URL, size: Int64, recognise: Bool) -> Reading {
    filesRead += 1
    if size > largestFile { return Reading(st: "too-large", why: "larger than 250 MB") }
    let k = kind(url.lastPathComponent)
    switch k {
    case .pdf: return readPDF(PDFDocument(url: url), recognise: recognise)
    case .picture: return readPicture(url, recognise: recognise)
    case .word, .excel, .powerpoint, .pages: return readZipped(url, k, recognise: recognise)
    case .wordOld: return readAttributed(url, .docFormat)
    case .rtf: return readAttributed(url, .rtf)
    case .plain: return readPlain(url)
    case .leftOut: return Reading(st: "left-out", why: "a kind of file that is not read")
    }
}
