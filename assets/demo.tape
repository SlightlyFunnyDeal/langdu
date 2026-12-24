# Run from the repository root with the release binary first on PATH, and
# Kokoro and Qwen3-0.6B in models/ (CONTRIBUTING.md). It plays aloud.
# cargo build --release && PATH=$PWD/target/release:$PATH vhs assets/demo.tape

Output assets/demo.gif
Require langdu

Set Shell bash
Set FontFamily "DejaVu Sans Mono, LXGW WenKai Mono TC"
Set FontSize 22
Set Width 1200
Set Height 640
Set Padding 10
Set Framerate 12
Set TypingSpeed 60ms

# A home of its own, so nothing of whoever records it shows, and the voice and
# the English made ahead, so the recording waits for neither.
Hide
Type@1ms "unset XDG_{CONFIG,DATA,CACHE,STATE}_HOME; models=$PWD/models text=$PWD/assets/demo.txt; export HOME=$(mktemp -d)"
Enter
Type@1ms "mkdir -p ~/.local/share/langdu && ln -s $models ~/.local/share/langdu/ && cd && cp $text 公園的早上.txt"
Enter
Type@1ms "langdu export --voice kokoro --translate 公園的早上.txt; clear; echo ready"
Enter
Wait+Screen@120s /^ready/
Type@1ms "clear"
Enter
Sleep 500ms
Show

Type "langdu 公園的早上.txt"
Sleep 500ms
Enter
Sleep 3s

Right@500ms 4
Sleep 500ms
Enter
Sleep 3s
Escape
Sleep 500ms

Type "y"
Sleep 1500ms
Type "e"
Sleep 1500ms

Space
Sleep 13s
