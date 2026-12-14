# Security

If you find a security problem in Rust Data Search or its watcher, please do not open a public issue.

Report it privately instead: on the page of this project on GitHub, open the "Security" tab and choose
"Report a vulnerability". Only the maintainer sees such a report.

Please say which versions you use (of the engine and of the watcher), what you did and what happened. Reports
are answered as time allows.

The engine reads only what the Tresorit Files and Mail Files connectors have already read, and the files in Box
Drive through its own reader. It is read only, makes no network connections and never returns a whole text. The
watcher reads one file of progress and writes nothing. A report is especially welcome on anything that would let
either of them write outside their own folders, reach a folder on a "do not index" list, return more than an
excerpt, make Box Drive download a file, open a network connection, or send anything anywhere.

Only the latest release is supported.
