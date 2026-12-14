// Rust Data Search Reader: started by the engine, one round at a time.
//   rust-data-search-reader --root <Box Drive's folder> --take <folder> [--take ...] [--keep-out <folder> ...]
//                           --out <its own folder> --recognise yes|no [--for <seconds>]
// It prints one line on its way out, with the state of the round, and ends.
import Foundation

switch readSettings(Array(CommandLine.arguments.dropFirst())) {
case .failure(let refusal):
    fputs("rust-data-search-reader \(readerVersion): \(refusal.why)\n", stderr)
    exit(2)
case .success(let settings):
    let state = runRound(settings)
    let line = (try? JSONEncoder().encode(state)).map { String(decoding: $0, as: UTF8.self) } ?? "{}"
    print(line)
    exit(0)
}
