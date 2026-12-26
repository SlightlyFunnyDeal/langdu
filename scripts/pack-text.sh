#!/bin/sh
# Packs the text at `$1` into the EPUB `$2`, called `$3` and written by `$4`:
# a chapter for each line that starts with `## `, a paragraph for each other,
# and nothing for a line that starts with `# `.
set -eu

text=$1
book=$(realpath -m "$2")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/META-INF"

printf 'application/epub+zip' > "$work/mimetype"
cat > "$work/META-INF/container.xml" <<'EOF'
<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>
EOF

awk -v work="$work" -v title="$3" -v author="$4" '
  function page(name, head, body) {
    print "<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"zh-Hant\"><head><title>" head "</title></head><body>" body "</body></html>" > (work "/" name)
    close(work "/" name)
  }
  function chapter() {
    if (!count) return
    name = sprintf("%03d.xhtml", count)
    page(name, head, body)
    items = items "<item id=\"c" count "\" href=\"" name "\" media-type=\"application/xhtml+xml\"/>\n"
    spine = spine "<itemref idref=\"c" count "\"/>\n"
    list = list "<li><a href=\"" name "\">" head "</a></li>\n"
  }
  /^# / || /^$/ { next }
  /^## / { chapter(); count++; head = substr($0, 4); body = "<h1>" head "</h1>"; next }
  { body = body "<p>" $0 "</p>" }
  END {
    chapter()
    page("contents.xhtml", title, "<nav epub:type=\"toc\"><ol>\n" list "</ol></nav>")
    print "<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"id\">\n" \
      "<metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:identifier id=\"id\">langdu:" title "</dc:identifier>" \
      "<dc:title>" title "</dc:title><dc:creator>" author "</dc:creator><dc:language>zh-Hant</dc:language></metadata>\n" \
      "<manifest><item id=\"contents\" href=\"contents.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n" items "</manifest>\n" \
      "<spine>" spine "</spine></package>" > (work "/book.opf")
  }
' "$text"

# The mimetype goes first and is not compressed, as an EPUB has it.
rm -f "$book"
cd "$work"
zip -qX0 "$book" mimetype
zip -qXr9 "$book" . -x mimetype
