# Rust Data Search: one search across Tresorit documents, Apple Mail and Box files on a Mac

A local, read-only search engine for the Claude desktop app on a Mac. It gives Claude one ranked list across the
documents that the [Tresorit Files](https://github.com/galexanderusso/tresorit-files) connector has read, the mail
that the [Mail Files](https://github.com/galexanderusso/mail-files) connector has read, and the files in Box Drive,
and finds them by their words or by their meaning, also in another language (English, Portuguese, Spanish).

It explores; it does not replace the exact search of each connector. It never returns a whole text: each result
carries a short excerpt and the exact call to read the item through the connector it belongs to. It makes no
network connection, and its index, its log and its model stay on the Mac's own disk.

This project holds two programs, with their own version numbers:

- **The engine, Rust Data Search 0.2.5**: an extension for the Claude desktop app (`.mcpb`). Inside it, beside the
  engine, lies a small reader of Box files, a Mac program made with Apple's own tools.
- **The watcher, Rust Data Search Watcher 0.2.1**: an optional icon in the menu bar that shows how far the
  engine's long work has got. It only reads the engine's file of progress.

This is an unofficial project. It is not made, endorsed or supported by Tresorit, Apple or Box, whose names are
their trademarks.

## What you need

- A Mac with macOS 14 (Sonoma) or newer, and the Claude desktop app.
- At least one source:
  - the Tresorit Files connector, for Tresorit documents;
  - the Mail Files connector, version 1.1.0 or newer, for mail;
  - Box Drive, for Box files.
- To open a Box file that a search has found: the [Mac Files](https://github.com/galexanderusso/mac-files) connector,
  version 1.1.0 or newer, or the Box connector. When 0.2.5 was released, the newest Mac Files published there was
  1.0.1, which does not read in Box Drive; until 1.1.0 is there, use the Box connector.
- For search by meaning (optional): the model `multilingual-e5-base`, three files of 1.13 GB together, downloaded
  by you from its page (see "The model" below), and about 2.5 GB of free memory while it is in use. Without it
  the engine searches by words.

## Install the engine

1. Download `rust-data-search-0.2.5-signed.mcpb` from the Releases page of this project and check its fingerprint
   (the release gives it; on a Mac, `shasum -a 256` followed by the file shows it).
2. Double-click the file, or in the Claude desktop app go to Settings > Extensions > Advanced settings > Install
   Extension and choose the file.
3. The settings can be left empty: the engine then finds Tresorit Files and Mail Files in their usual folders and
   reads all of Box Drive. To read only some folders of Box, or none, see "Which part of Box is read" in
   [connector/README.md](connector/README.md).
4. Start a new chat and ask Claude for "the status of Rust Data Search". After an install or an update the engine
   first tries itself on made-up documents, mail and Box files, by itself, within moments of its start. It takes
   nothing in and answers no search until that self-check has passed.

The first reading of everything takes time: 0.3 to 1 second for each page that needs text recognition
(scans and pictures in Box, on mains power only), and a long pass through the model for search by meaning. The
engine works in the background while the Claude app is open, saves its progress as it goes, and searches what it
has already taken in meanwhile.

## The model

Searching by meaning uses the model `multilingual-e5-base`, published by its makers on Hugging Face as
[intfloat/multilingual-e5-base](https://huggingface.co/intfloat/multilingual-e5-base) under the MIT licence. The
installer does not carry it and the engine never fetches it. Download `config.json`, `tokenizer.json` and
`model.safetensors` from that page and put them in `RustDataSearch/model/multilingual-e5-base/` in your home
folder (or in the engine folder you chose). The engine checks each file by its SHA-256 fingerprint before use;
the fingerprints are listed in [connector/README.md](connector/README.md).

## Install the watcher (optional)

1. Download `rust-data-search-watcher-0.2.1-signed.zip` from the same release and check its fingerprint.
2. Open the zip and move "Rust Data Search Watcher" into Applications. Open it from there.
3. macOS may ask whether the watcher may show notifications: it uses them only to say that long work is done, or
   that it has been stuck for an hour.

The icon stays in the menu bar: an empty outline when there is no long work, filling with gold while long work
lasts. Its menu shows the bars of each source, and has the lines "Open at login" (macOS's own start at login,
switched on or off only by your click), "Hide until there is long work" and "Quit the watcher". It reads one file,
`progress.json` in the engine folder, which holds counts and times only. It writes nothing and opens no
connection.

## Signed by the author and notarised by Apple

The engine, the reader of Box files and the watcher in the release are signed with the author's Developer ID and
accepted (notarised) by Apple, so macOS opens them without a warning. On a Mac, `codesign -dv --verbose=2`
followed by a program shows the signature. The signature was added to programs already checked: apart from it,
they are the programs as built from this repository with the same tools. Other versions of the tools give other
bytes from the same source. The tools were:

- the engine 0.2.5 and its reader of Box files: Rust 1.100.0 (the engine) and Apple's Command Line Tools 27.3 with
  the macOS SDK 27.3;
- the watcher 0.2.1: Apple's Command Line Tools 27.2 with the macOS SDK 27.2.

## What it reads, and what it never does

- **Tresorit**: the search index of Tresorit Files, read only. It takes nothing while Tresorit Files has no
  confirmed "do not index" list, and a folder on that list is never taken in.
- **Mail**: the search index of Mail Files, and only mailboxes that Mail Files marks as covered.
- **Box**: its reader reads Box Drive, all of it or only the folders named in the settings, never a folder on its
  "not to index" list, and never makes Box Drive download a file that is kept only online. It writes only into its
  own folder inside the engine folder.
- The "do not index" lists of the connectors are read again at every search: a text dropped because of one is
  held back from the very next search, and leaves the engine's files at the engine's next look.
- It never writes into the folders of the connectors, never opens Tresorit or Mail itself, and never returns a
  whole text. Every search and refusal is written to its own access log, which holds the questions, never the
  excerpts.
- On battery it stops taking in at 15% and goes on searching.

[connector/README.md](connector/README.md), the README inside the installer, describes the three tools, every
setting and how the search ranks its results, in full.

## Known limits of this version

- If Box Drive's folder is there but shows no files (for example while Box Drive is signed out), the engine lets
  go of the Box files it held at its next look, and takes them in again once Box Drive shows them again.
- The engine reads some kinds of Box files, Pages for one, that Mac Files may refuse to read. The Box connector
  remains the way to those, where it is connected.
- It is not the exact search: exact wording, parts of words, what arrived a minute ago, and the proof that
  something is not there stay with the exact search of each connector. Nothing found is never proof that something
  does not exist.
- Search by meaning needs the model and about 2.5 GB of memory. Spreadsheets are searched by words only.

## What was tested, and what was not

Tested, for engine 0.2.5:

- The full set of tests on a Mac with Apple silicon: 113 tests, passed three times in a row with every core busy,
  and passed again on the signed program taken out of the released installer. They run on made-up documents,
  mail and Box files, with the real reader of Box files and the real model.
- Built a second time, independently, on Linux from the libraries in `vendor/` with nothing fetched: the tests
  passed there too, apart from the 12 that need the reader (a Mac program) or the model's files, which were left
  out.
- The self-check, which the engine runs by itself after every install and update: 35 checks on the Mac.
- An update over 0.2.4, in the tests.
- Earlier versions have been in use on one Mac since 0.1.17 and on a second Mac since 0.2.0, reading Tresorit, mail
  and Box Drive (one folder of it until 0.2.3, all of it on one Mac since). 0.2.5 differs from 0.2.4 in two points:
  a Box result now gives the call to read the file through Mac Files first, and the word `none` in "Box folders to
  take" removes the reader's own copies only once the engine's record of Box has really been saved.
- Reading all of a large Box Drive on a real Mac, with 0.2.3 (its reader has the same source as that of 0.2.5):
  15,227 files, of which 10,119 were read (4,501 of them by text recognition), 3,377 pictures with almost no text
  were left out, 1,062 could not be read and 669 were of kinds that are not read. Everything read could be searched
  by words about an hour after the start; the pass through the model for search by meaning took the rest of that
  evening.

Tested, for watcher 0.2.1: the checks of its deciding part; installed signed on a Mac and opened without a warning
from macOS; in use since.

Not tested:

- Macs with Intel processors (the programs are built for both kinds of chip), and other versions of macOS.
- 0.2.5 itself in daily use: when it was released it was not yet installed on any Mac.
- Reading a real Box file through Mac Files with the call that a result now gives.
- No system-call trace was made: that no network connection is attempted rests on the programs themselves, which
  contain no network code, and on checks that look at what the programs ask of the system.

## What is in this repository

- `src/`: the engine, in Rust. `tests/`: its tests, on made-up material only.
- `reader/`: the reader of Box files, in Swift, with its checks. `watcher/`: the watcher, in Swift, with its checks.
- `connector/`: the installer's sheet (`manifest.json`), its README and its icon.
- `vendor/`: every library the engine is built from, exactly as recorded in `Cargo.lock`. `Cargo.toml` and
  `.cargo/config.toml` make a build fetch nothing.
- `tools/check.sh`: the checks; `tools/pack.sh`: packs the installer; `tools/no-home-path.sh`: checks that a
  program holds no path of the computer it was built on; `tools/expected/`: what the checks compare against;
  `tools/hooks/pre-commit`: runs the quick checks before a commit; `tools/make-fold-table.mjs`: made a table that
  the engine uses to fold letters.
- `CHANGELOG.md`: what changed in each version of the engine and of the watcher.

## Checking and building it yourself

On a Mac with Rust (Rust's own tools, `cargo`) and Apple's command line tools:

    sh tools/check.sh quick     the structure checks, the reader, the watcher and all tests
    sh tools/check.sh full      also the engine as it is handed over (both kinds of chip) and the fingerprint
                                over every file in vendor/

The quick and full checks also run on Linux, apart from the reader and the watcher, which are Mac programs. The
tests that need the model run only where its three files are in place; elsewhere they say LEFT OUT.

`sh tools/pack.sh` runs the full check and packs the installer into `releases/`, unsigned. The engine is built so
that it holds no path of the computer it was built on.

## Support

Extensively tested. Provided as it is, without warranty. For questions or problems, open an issue in this
project; they are answered as time allows.

## Licence

MIT: see the file `LICENSE`. The libraries in `vendor/` keep their own licences, and the model its own: see
`THIRD-PARTY-NOTICES.md`.
