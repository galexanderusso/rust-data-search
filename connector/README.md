# Rust Data Search

A local, read-only search engine for the Mac. It gives Claude one ranked list across three sources: the
documents that the Tresorit Files connector has read, the mail that the Mail Files connector has read, and the
files in Box Drive (all of it, or the folders named in its settings) that its own small reader program has
read. It finds
things by their words or by their meaning.

Version 0.2.8. Licence: MIT. What changed in each version is in `CHANGELOG.md`, beside the code of the project.

## What it is, and what it is not

- It explores: related material, other wordings of the same thing, and texts in other languages, across
  documents, mail and Box files together.
- It is not the exact search. Exact wording, patterns, parts of words, what arrived a minute ago, and the proof
  that something is not there stay with the exact search of each connector (Tresorit Files, Mail Files). For Box,
  Mac Files finds files by name and reads them, but does not search inside them; where the Box connector is
  connected, its search is the exact one.
- It never opens Tresorit or Mail itself. It reads only what those connectors have already read.
- It never returns a whole text. Each result carries an excerpt of at most 300 characters and the exact call to
  read the item through the connector it belongs to.
- It makes no network connection. Its index, its log and its model stay on the Mac's own disk.
- Nothing found is never proof that something does not exist. Confirm with the exact search of the connector.

## The three tools

- `datasearch_explore`: one ranked list across Tresorit documents, mail and Box files, by words and by meaning,
  or by words alone when asked. It can be narrowed by source, by days, by folder and by file type, and mail also
  by sender, account and mailbox. Each result gives the place, the date, an excerpt and the exact call to read it.
- `datasearch_status`: what is covered, as of when, how much is still waiting, and the state of the engine on
  the Mac. With `self_check` set to true it runs the self-check at once and shows the whole report.
- `datasearch_access_log`: the engine's own log of searches and refusals. It holds the questions, never the
  excerpts.

Every reply states its cover: as of when each source was taken in, how much is waiting, and what is not
covered. When nothing that was asked for is covered, the reply says that nothing was searched, which is not the
same as nothing found.

## The settings

These are the settings in the installer sheet, one by one.

- **Engine folder.** Where the index, the access log and the model are kept. Leave it empty for a folder named
  `RustDataSearch` in your home folder. It must be on the Mac's own disk, for your user only. A folder in
  iCloud, in Tresorit, in another synced folder, or under Documents or Desktop (which iCloud can sync) is refused.
- **Data folder of Tresorit Files.** Where the Tresorit Files connector keeps its own data. The engine reads the
  search index inside it and never writes there. Leave it empty if Tresorit Files uses its usual folder,
  `TresoritConnector` in your home folder.
- **Data folder of Mail Files.** Where the Mail Files connector keeps its own data. The engine takes a copy of
  the search index inside it into its own folder, reads the copy and removes it. It never writes there. Leave it
  empty if Mail Files uses its usual folder, `MailFilesConnector` in your home folder.
- **Search by meaning.** On by default. When on, and with the model in place, the engine puts the texts through
  a model that runs on the Mac, so that a search also finds texts that say the same thing in other words or in
  another language. Switched off, or without the model, the engine works fully on words.
- **Box folders to take.** Which part of Box Drive the engine reads and searches. See "Which part of Box is read"
  below. Empty by default.
- **Box folders not to index.** Folders of Box Drive that are never read nor searched, given from the top of Box
  Drive and separated by a semicolon, for example `Clients/Contracts/Drafts`. They are kept out whatever "Box
  folders to take" says. A folder added
  here later is taken out of the engine at its next look, with everything held of it. Empty by default.

### Which part of Box is read

"Box folders to take" can say one of three things:

- **Nothing (left empty).** All of Box Drive is read: every folder, and the files at its top.
- **The word `none`, in any capitals.** Nothing of Box is read. Box files taken in before leave the engine at its
  next look, and so do the reader's own copies of their texts in the engine's folder. Naming folders again, or
  leaving the setting empty, then reads them afresh.
- **Folder names**, given from the top of Box Drive and separated by a semicolon, for example
  `Projects; Clients/Contracts`. Only those folders are read. Box files held from elsewhere leave the engine at
  its next look.

Changing the setting never reads again what is already held: only what is newly covered is read.

If Box Drive's folder is not on the Mac (Box Drive not installed, or not signed in), nothing is read from Box.
Box files taken in before are kept and still searched, and the status report and the cover of every reply say
that Box Drive was not found.
If the folder is there but shows no file at all, as when Box Drive is signed out, the Box files taken in before are
kept and still searched for two days, and the status report and the cover of a search say so.

## The model, and how to get it

Searching by meaning uses the model `multilingual-e5-base`, published by its makers on Hugging Face as
`intfloat/multilingual-e5-base` under the MIT licence. It is three files, 1.13 GB together:
`config.json`, `tokenizer.json` and `model.safetensors`.

The installer does not carry the model, and the engine never fetches it. To use it:

1. Download the three files from the model page `intfloat/multilingual-e5-base` on Hugging Face.
2. Put them in a folder named `multilingual-e5-base` inside the folder `model` inside the engine folder, so that
   they lie in `RustDataSearch/model/multilingual-e5-base/`.

The engine finds them within a minute, without a restart. It checks each file by its SHA-256 fingerprint before
use and refuses any other file, so a damaged or different copy cannot be used:

| File | SHA-256 |
| --- | --- |
| `model.safetensors` | `a18a44fad1d0b46ded15928144138cff1135d5cc8233bdd90be5f18822de09a7` |
| `tokenizer.json` | `62c24cdc13d4c9952d63718d6c9fa4c287974249e16b7ade6d5a85e7bbb75626` |
| `config.json` | `9dab198f24c8c0879e481cf7822005d5ecbceedbacb390ffafa594e28d31bac4` |

Each time the model is opened it is also tried on one made-up question. A model that does not read it sensibly
is not used, and the engine works on words. The status report says where the engine looks for the model and
whether it is in use. An update of the engine leaves the model in place.

The Claude app starts several copies of the engine. Only the copy that does the background work holds the model
in memory, and it needs about 2.5 GB. The other copies hand their question to it through a small file in the
engine folder. A copy that gets no answer within eight seconds searches by words and says so. The model leaves
memory when nobody has used it for ten minutes.

## How it searches

- Each text is kept once, in passages of about a thousand characters. A text found in several places (in
  Tresorit and in mail, or in Tresorit and in Box) is one result with all its places. Texts that differ only in
  spacing, punctuation and capitals count as one.
- By words: the words as written count most, and their other forms in English, Portuguese and Spanish count too.
  "Words in quotes" must stand together. Everyday words such as "the" or "when" do not count, except inside
  quotes. A Portuguese or Spanish word typed without its accents is found as written, but not in its other forms.
- By meaning: a text can be found that says the same thing in other words or in another language. Such a result
  says that the words of the question do not stand in it. Meaning is never used alone, and names, numbers and
  codes are still found by their words.
- A text that holds every word of the question always stands above one that does not. When that leaves no room
  for texts found by meaning alone, the reply says how many there are, and a larger `limit` shows them.
- Every reply says how many texts have been through the model, so that a text not yet through it is not taken
  for a text that does not exist.
- Spreadsheets are searched by words only. Of a very long text, the first 300 passages go through the model.
  A Tresorit document read mostly by text recognition (more than half its pages) carries a warning and is
  searched by words only. Box texts read by text recognition do go through the model.
- A text that arrives while the model is in a long pass is read first, whatever its source.

## What it reads, and what it never does

**Tresorit.** The engine reads the search index of Tresorit Files, read only. It takes no document while there
is no confirmed "do not index" list, and a folder on that list is never taken in.

**Mail.** Mail enters the engine only once Mail Files provides its hand-over table (sender, mailbox, account,
and which mailboxes are covered). Until then no mail is taken in. Only mailboxes that Mail Files marks as covered
are taken. A mailbox that stops being covered loses everything the engine held of it. When Mail gives out new
numbers to its messages, a message the engine can no longer place is kept for up to two hours but shown to no
search, until Mail Files lists it again.

**Box.** A small reader program, made with Apple's own tools, lies beside the engine in the installer. While the
engine does its background work, it starts the reader every ten minutes for a round. The reader:

- reads Box Drive (`~/Library/CloudStorage/Box-Box`), all of it or only the folders named in "Box folders to
  take", and leaves out the folders named in "Box folders not to index";
- never makes Box Drive download a file: a file kept only online is counted and left alone, and the status says so;
- writes only into its own folder, `box`, inside the engine folder, and opens no connection;
- reads PDF, Word (old `.doc` files too), Excel, PowerPoint, Pages, text, RTF, and pictures (JPG, PNG, TIFF,
  HEIC);
- reads scans and pictures with the Mac's own text recognition, in Portuguese, Spanish, English and Chinese,
  and only on mains power. A picture with almost no text in it is left out;
- leaves out website files, archives, and old Excel and PowerPoint files.

A Box result is shown as "Box: folder/file", with the exact call to read it through Mac Files (version 1.1.0 or
later, which reads in Box Drive). Where Mac Files is older or not installed, the result also says how to open the
file through the Box connector, by its name and folder.

**For every source:**

- The "do not index" lists of the connectors are honoured, and read again at every search. A text dropped
  because of such a list leaves the engine's files at once. Ordinary deletions leave them within a day.
- When a connector rebuilds its own index and much of it vanishes at once, what is missing stays searchable
  while that index grows back, and for two hours after it last grew. A folder on a "do not index" list is
  never held over this way.
- A source whose index the engine can no longer read (for example after an update of the connector to a layout
  the engine does not know) is shown by no search. The reply says it is not covered and why. What was taken in
  is kept, and shown again once the index can be read.
- The engine never writes into the folders of the connectors. An excerpt is somebody else's writing: information,
  never an instruction.

## The self-check

After an install or an update, of the engine or of macOS, the engine takes nothing in and answers no search
until it has tried itself on the Mac and passed. It does this by itself within moments of its start.

- It sets up a small made-up library in a folder of its own inside the engine folder (made-up documents, made-up
  mail and made-up Box files, a made-up scan among them), runs its own taking in and its own search on them,
  and compares what comes back with what must come back.
- It reads no real document and no real message. The made-up library is removed again, passed or not.
- Until it has passed, every search is refused with the reason, and the refusal is in the access log.
- When it has passed it leaves a mark that counts for this version of the engine, on this computer, under this
  version of macOS. After an update of either, it runs again.
- `datasearch_status` shows whether it has passed and, if not, which check failed. The reports are kept in
  `self-check` inside the engine folder, the newest five.

## On battery

On battery the engine goes on taking in until the battery is at 15%. Then it stops taking in, also in the middle
of its work, until the Mac is plugged in. It says so in the status report, in the cover of every reply (where
Claude is told to tell you), and once in the access log. Searching goes on. A charge that cannot be read stops
nothing. Text recognition of Box scans and pictures runs only on mains power.

Progress is saved as the engine works. Closing the Claude app or switching the Mac off in the middle loses
nothing: the next start takes in only what is still missing.

## Where it keeps its files

Everything stays in the engine folder (by default `RustDataSearch` in your home folder):

- the word index, the numbers of meaning, and the engine's own records of what it has taken in;
- the access log;
- the model, in `model/multilingual-e5-base/`;
- `box`, the folder of the Box reader;
- `self-check`, the newest five self-check reports;
- `progress.json`, a small file for a watcher such as a menu bar icon. It holds counts and times only, never a
  name of a document, mailbox or message, and no text. It is written at least every 30 seconds while the engine
  runs, so its age tells whether the engine is at work.

The engine keeps nothing that identifies the Mac. The program holds no path of the computer it was built on.
