# Security policy

## Supported versions

Security fixes go into the latest release only, since one maintainer keeps one
line of releases. Update to it to get a fix.

## Reporting a vulnerability

Use GitHub's private vulnerability reporting: on the repository's **Security**
tab, choose **Report a vulnerability**. Don't open a public issue or pull
request for a security problem.

Say which version and which part are affected (the reader in a terminal or a
window, or a command: `export`, `fetch` or `dict`), how to reproduce the
problem, and what an attacker could do with it. Reports are handled on a
best-effort basis and answered on the report itself. If you want credit, the
advisory will name you.

Security bugs are most likely where langdu reads what it did not write: the
books it opens, EPUBs and text; the web pages and news feeds it fetches; the
dictionaries it imports, from StarDict tarballs and zips, MDict, DSL and
spreadsheets; and the files `langdu fetch` downloads, each held, where its
manifest pins a sha256, to that sum before it is kept.
