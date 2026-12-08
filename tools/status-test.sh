#!/usr/bin/env bash
#
# What the bar under a Claude Code conversation reads (apps/macos/Sources/Keep/
# Model/ClaudeStatus.swift): the status line's JSON, the agents listed under
# the prompt, and whether the prompt is empty. Built from that file alone: no
# app. Seconds.
#
#   tools/status-test.sh             the check
#   tools/status-test.sh --sabotage  and then agents counted above the prompt,
#                                    and a draft taken for an empty prompt,
#                                    each of which it must fail
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-status-XXXXXX)
trap 'rm -rf "$WORK"' EXIT
SOURCE=apps/macos/Sources/Keep/Model/ClaudeStatus.swift

build() {  # build <ClaudeStatus.swift>
    swiftc -O "$1" tools/status-test/main.swift -o "$WORK/test" 2>"$WORK/build.log" || {
        grep -E "error" "$WORK/build.log" | head -5; return 1; }
}

build "$SOURCE" || exit 1
"$WORK/test"
status=$?
[ "${1:-}" = "--sabotage" ] || exit $status
[ $status -eq 0 ] || { echo "the check itself fails; nothing to sabotage"; exit 1; }

echo
echo "sabotage: agents are counted from the whole screen"
sed 's/guard let rule = lines.lastIndex(where: isRule) else { return 0 }/let rule = -1/' "$SOURCE" > "$WORK/Sabotaged.swift"
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi

echo "sabotage: any prompt counts as empty"
sed 's/return line == "❯" || line == ">"/return true/' "$SOURCE" > "$WORK/Sabotaged.swift"
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi

echo "sabotage: the words are taken for the question wherever the pointer is"
sed 's/guard t.hasPrefix("❯") else { continue }/_ = t/' "$SOURCE" > "$WORK/Sabotaged.swift"
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi

echo "sabotage: the whole screen is the question again, the shell's lines and all"
sed 's/let start = lines.lastIndex { $0.hasPrefix(rule) }.map { $0 + 1 } ?? 0/let start = 0/' "$SOURCE" > "$WORK/Sabotaged.swift"
grep -q 'let start = 0' "$WORK/Sabotaged.swift" || { echo "sabotage did not apply"; exit 1; }
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi

echo "sabotage: the question's footer anywhere in it"
sed 's/block.last?.contains("Enter to confirm") == true,/block.contains(where: { $0.contains("Enter to confirm") }),/' "$SOURCE" > "$WORK/Sabotaged.swift"
grep -q 'block.contains(where: { $0.contains("Enter to confirm") })' "$WORK/Sabotaged.swift" || { echo "sabotage did not apply"; exit 1; }
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi

echo "sabotage: any number of pointers in the question"
sed 's/guard block.filter({ $0.hasPrefix("❯") }).count == 1 else { return nil }/_ = 0/' "$SOURCE" > "$WORK/Sabotaged.swift"
grep -q '^        _ = 0$' "$WORK/Sabotaged.swift" || { echo "sabotage did not apply"; exit 1; }
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi

echo "sabotage: a choice is found by the start of its name alone"
sed 's/if rest.isEmpty || rest.first == " " || rest.first == "(" || rest.first == "…" { return n }/return n/' "$SOURCE" > "$WORK/Sabotaged.swift"
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi

echo "sabotage: Codex's footer read without its effort"
sed 's/private static let effortPattern = "minimal|low|medium|high|xhigh|max|ultra|none"/private static let effortPattern = "none"/' "$SOURCE" > "$WORK/Sabotaged.swift"
grep -q 'effortPattern = "none"' "$WORK/Sabotaged.swift" || { echo "sabotage did not apply"; exit 1; }
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi

echo "sabotage: the context counts the answer's output too"
sed 's/\["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"\]/["input_tokens", "output_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"]/' "$SOURCE" > "$WORK/Sabotaged.swift"
grep -q '"output_tokens", "cache_creation' "$WORK/Sabotaged.swift" || { echo "sabotage did not apply"; exit 1; }
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi

echo "sabotage: dim text is kept on the coloured screen"
sed 's/case 2: dim = true/case 2: dim = false/' "$SOURCE" > "$WORK/Sabotaged.swift"
grep -q 'case 2: dim = false' "$WORK/Sabotaged.swift" || { echo "sabotage did not apply"; exit 1; }
build "$WORK/Sabotaged.swift" || exit 1
if "$WORK/test" >/dev/null; then echo "NOT CAUGHT"; exit 1; else echo "caught"; fi
