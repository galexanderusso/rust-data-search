# Changelog

What changed in each version of the engine, newest first.

The engine and the menu bar watcher (Rust Data Search Watcher, a separate program) have separate version
numbers. Engine 0.2.8 goes with watcher 0.2.1.

## 0.2.8

- The watcher is not changed: it stays at 0.2.1. The reader of Box files is now 0.2.3.
- A picture with a side of 2 pixels or less holds no text, and the Mac's text recognition is not asked about it: it
  refuses such a picture each time. Before, the reader asked again at every round, so the repair after the update
  never ended. A page of a PDF that is that small counts the same way.
- When the text recognition does not answer for a file, the file's record says so. Before, a file that had first
  waited for mains power went on saying that it waited, on mains power too, and held the progress of Box below 100%.
- A file that gets no answer at three rounds in which the recognition answered for other files is set aside, with
  that reason. It is read again when it changes, or by a later version of the reader. A text already held of the same
  content is kept. A round in which the recognition answers for nothing never counts.
- The status names the files that got no answer, the first five, each with its reason: places and reasons, never
  text.
- On battery, a file that the repair is to read again keeps its text in the search. Before, it left the search until
  the Mac was on mains power.
- When Apple's finder of text boxes does not answer, the picture is read again at the next round. Before, its Chinese
  lines could be left out without a word.
- Once, after the update, the reader reads again every PDF, picture and Pages document of Box it had read. An earlier
  reader could leave out a page or the Chinese lines when the recognition did not answer, and its record often does
  not show it. Text recognition runs on mains power only, new files go first, and what is held stays in the search
  meanwhile. The files are counted with the repair, from zero, and the engine takes in again those whose text changed.
- When Box Drive's folder is there but shows no file, as when Box Drive is signed out, the Box files are kept and
  still searched for two days, and the status and the cover of a search say so. Before, they were let go after two
  hours at most.

## 0.2.7 (not published on its own)

- The watcher is not changed: it stays at 0.2.1. The reader of Box files is now 0.2.2.
- When the Mac's text recognition does not answer, the reader of Box files reads the file again at its next round.
  The recognition fails in this way while macOS prepares it, for instance for a program it has not seen before,
  and while many programs ask at once. Before, the reader took such a failure for a picture with almost no text,
  or a PDF with no text, and kept that verdict until the file changed, so the file was missing from the search.
  A file that the repair after the update reads again keeps its text meanwhile, and stays on the repair's list.
- Once, after the update, the reader reads again every scan, picture and Pages document that an earlier reader
  marked as a picture with almost no text or as holding no text. Text recognition runs on mains power only, as
  always. The reader's state and the access log count these files with the repair, and the engine takes in again
  those whose text came back.

## 0.2.6 (not published on its own)

- The watcher is not changed: it stays at 0.2.1. The reader of Box files is now 0.2.1.
- The reader of Box files takes the text of a file whose content it already holds elsewhere only from a place
  that still holds that text, and only at the length known for it. Before, when one file had changed and another
  file held its old content, the second could take the new text of the first within the same round. When the
  lengths differed, the engine would not take the text in and waited. When they were the same, the wrong text
  went into the index.
- Once, after the update, the reader reads again every file whose text may be such a wrong copy: a text whose
  length is not the one in its catalog, and a text that is exactly the text of a file of other content. The usual
  rules hold: text recognition on mains power only, and nothing kept only online is opened. Its state and the
  access log say how many files were read again, how many came out with another text, and how many are left.
- The engine takes in again the files whose text the repair changed, even when their size, date and length are
  the same as before.
- In the status, the Box files that wait are named with their reason, the first five, as for Tresorit and mail:
  places and reasons, never text.

## 0.2.5

- The watcher is not changed: it stays at 0.2.1. The source of the reader of Box files is not changed either, but
  the reader was built again with newer Apple tools (Command Line Tools 27.3), which is why its fingerprint
  differs from that of the reader in 0.2.4.
- A Box result now gives the exact call to read the file through Mac Files (version 1.1.0 or later, which reads
  in Box Drive). Where Mac Files is older or not installed, the result still says how to open the file through the
  Box connector, by its name and folder.
- Where the engine names the exact searches, it now says that Mac Files has none inside Box files: look for the
  file by its name with Mac Files and read it, or use the Box connector's search where that is connected.
- The word `none` in "Box folders to take" removes the reader's own copies of the texts only once the engine's
  record that nothing of Box is held has really been saved. If it could not be saved, the copies stay until the
  next look, and the access log says so.

## 0.2.4

- The watcher is not changed: it stays at 0.2.1. The reader of Box files is not changed either.

- The word `none` in "Box folders to take" now also removes the reader's own copies of the texts from the
  engine's folder, once nothing of Box is held any more. Naming folders again, or leaving the setting empty,
  then reads them afresh.
- The icon is drawn anew from the same drawing. It holds only the picture: no record of how it was made.
- The checks look that no file of the project, outside the libraries, holds such a record.

## 0.2.3

- The watcher is not changed: it stays at 0.2.1. The reader of Box files is not changed either.

- "Box folders to take" left empty now reads all of Box Drive: every folder, and the files at its top. The word
  `none`, in any capitals, reads nothing of Box and lets go what was held, as before. Folder names read only
  those folders, as before. "Box folders not to index" holds in all three cases.
- The waiting of 0.2.2 is gone: an empty setting no longer keeps what is held while reading nothing new. After an
  update with the setting empty, what is held is kept and not read again, and the rest of Box Drive is read.
- If Box Drive's folder is not on the Mac, nothing is read from Box and nothing held is dropped. The status
  report and the cover of every reply say that Box Drive was not found.
- The self-check also tries its made-up Box Drive with the setting empty.

## 0.2.2

- The watcher is not changed: it stays at 0.2.1.

- "Box folders to take" has no value of its own any more: left empty, Box is not read at all. The examples in
  the installer sheet are made-up names.
- If the setting is empty while Box files taken in before are still held, the engine keeps them and still shows
  them, reads nothing new from Box, and says so in the status report, in the cover of every reply and once in
  the access log. Naming folders again goes on without reading anything again. The word `none` lets Box go:
  everything held of Box leaves the engine at its next look.
- The program holds no path of the computer it was built on.
- The installer sheet names the MIT licence.

## 0.2.1

- The clean-up of the word index now lets the search library finish its own background merging first, so the
  two no longer clash. Before, Tresorit could show as not covered for one look.
- A clean-up that fails no longer drops a source. What was taken in is saved first, the source stays covered,
  the access log says so, and the clean-up is tried again later. Until it is done, the status says that what was
  dropped because of a "do not index" list is still in the files of the word index (shown by no search).

## 0.2.0

- Box joins as a third source, through a small reader program of its own that lies beside the engine and runs
  every ten minutes. It reads only the folders named in the settings, never makes Box Drive download a file,
  writes only into its own folder and opens no connection.
- The reader takes PDF, Word (old `.doc` too), Excel, PowerPoint, Pages, text, RTF and pictures. Scans and
  pictures are read by the Mac's own text recognition, on mains power only.
- `datasearch_explore` takes `source: "box"`. Box texts go through the model too, scans included.
- A text that arrives during a long pass of the model is read first, whatever its source.
- Two new settings: "Box folders to take" and "Box folders not to index".
- The progress file moves to version 2, with one pass per source and kind of search.
- The self-check also runs the real reader on made-up files.

## 0.1.19

- Two messages of one mailbox received in the same second are told apart by their Message-ID, so a reused
  number no longer keeps the wrong text.
- When another copy of the engine takes over the background work, the pass of the model keeps its figures.
- The progress file says whether the self-check has passed, and also gives its times as plain numbers.

## 0.1.18

- A message that Mail Files no longer lists is kept for up to two hours but shown to no search.
- A search no longer copies the whole index of Mail Files while mail is still being taken in.
- The status report shows a progress bar for each source and kind of search, with the time left.
- New file `progress.json` for a watcher outside the engine: counts and times only, no names and no text.

## 0.1.17

- A long scan of which only part was read by text recognition keeps its warning.
- When texts found by meaning alone have no room on the page, the reply says how many there are.

## 0.1.16

- Every self-check report keeps a name of its own, even when two run in the same second.
- The mark of a passed self-check is tied to the computer, not to its network name.
- The engine folder is refused under Documents and Desktop as well.
- The installer carries an icon.
- A text that holds every word of the question is never placed below one that does not.
- A source whose index the engine can no longer read is shown by no search, and the reply says why.
- A document counts as a scan only when more than half its pages were read by text recognition.
- The engine reads the changed hand-over table of Mail Files: mailboxes by Mail's own number, accounts with their
  identifier.

## 0.1.15

- The program inside the installer is sealed as a whole, for both Apple and Intel chips.

## 0.1.14

- The self-check: after an install or an update, the engine tries itself on made-up documents and mail before it
  takes anything in or answers any search.
- `datasearch_status` shows the result, and with `self_check` runs the check at once. The newest five reports are
  kept.
- The model is tried on one made-up question each time it is opened.

## 0.1.13

- The engine uses the model `multilingual-e5-base`. It puts the right text first more often than the earlier
  model, reads half as fast, and needs about 2.5 GB of memory.
- Numbers of meaning made with the earlier model are removed.

## 0.1.12

- The engine knows a second model, `multilingual-e5-base`, beside `multilingual-e5-small`, so the two can be
  measured against each other.
- When the model in use changes, the numbers of the other model are removed.

## 0.1.11

- Repair: with "Search by meaning" off, the numbers of meaning of a text put on a "do not index" list now leave
  the file at once.

## 0.1.10

- Words and meaning are merged in a better way. Meaning brings only as many texts as the list is to show.

## 0.1.9

- Searching by meaning: words and meaning together in one list. A search by words alone remains, and is used
  whenever meaning is not to be had.
- Only one copy of the engine holds the model; the others hand their question to it through a file.
- Everyday words of a question no longer count in a search by words, except inside quotes.

## 0.1.8

- The pass of the model: texts are put through it in the background, passage by passage. Spreadsheets and scans
  are left to words alone. The search does not use it yet.

## 0.1.7

- On battery, taking in stops at 15% until the Mac is plugged in. Searching goes on.

## 0.1.6

- A text dropped because of a "do not index" list leaves the index files at once; ordinary deletions within a
  day.
- Progress is saved as the engine works, so a stop in the middle loses nothing.

## 0.1.5

- A text is known by its fingerprint, so renamed folders and moved messages are followed without reading again.
- When a connector rebuilds its index, what is missing stays searchable for a while.
- Texts that differ only in spacing, punctuation and capitals are one result.

## 0.1.4

- Mail: the engine reads a copy of the index of Mail Files, and takes mail only with the hand-over table and only
  from covered mailboxes.
- One ranked list across documents and mail.

## 0.1.3

- Search by words, with word forms in English, Portuguese and Spanish, phrases in quotes, and filters by source,
  days, folder and file type. Every reply states its cover.

## 0.1.2

- Tresorit: the engine reads the index of Tresorit Files, read only, and keeps a record of each readable
  document. Nothing can be searched yet.

## 0.1.1

- The engine can open the model from a folder on the Mac after checking its files by their fingerprints.

## 0.1.0

- First version: the program starts as a connector, offers its three tools, reports its status, keeps its
  access log, and of several copies running at once exactly one does the background work.
