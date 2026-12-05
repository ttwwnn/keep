#!/usr/bin/env bash
#
# The keyboard's model on the Mac: the shortcuts file's grammar, what a key
# may not be, how it is drawn, reading and writing atalhos.json
# (apps/macos/Sources/Keep/Model/Shortcuts.swift), and the window's focus
# history (Model/FocusHistory.swift), through the cases the Windows app and
# the core run too (apps/windows/src/atalhos.cases.json and
# focusHistory.cases.json); and the cursor's effects (Model/CursorEffect.swift),
# each compiled the way libghostty compiles a custom shader: behind the prefix
# read out of vendor/'s libghostty, by glslangValidator (brew install glslang).
# No app. Seconds.
#
#   tools/atalhos-test.sh             the check
#   tools/atalhos-test.sh --sabotage  and then broken models, each of which
#                                     it must fail
set -uo pipefail
cd "$(dirname "$0")/.."
WORK=$(mktemp -d /tmp/keep-atalhos-XXXXXX)
trap 'rm -rf "$WORK"' EXIT
MODEL=apps/macos/Sources/Keep/Model
SOURCES=("$MODEL/Command.swift" "$MODEL/Shortcuts.swift" "$MODEL/FocusHistory.swift" "$MODEL/CursorEffect.swift")
CASES=(apps/windows/src/atalhos.cases.json apps/windows/src/focusHistory.cases.json)
LIBGHOSTTY=vendor/GhosttyKit.xcframework/macos-arm64/libghostty-internal.a

build() {  # build <source>... (the model, whole)
    swiftc -O "$@" tools/atalhos-test/main.swift -o "$WORK/test" 2>"$WORK/build.log" || {
        grep -E "error" "$WORK/build.log" | head -5; return 1; }
}

command -v glslangValidator >/dev/null || { echo "glslangValidator is missing: brew install glslang"; exit 1; }
[ -f "$LIBGHOSTTY" ] || { echo "no $LIBGHOSTTY (vendor/ is the main checkout's: link it)"; exit 1; }
python3 tools/atalhos-test/ghostty-prefix.py "$LIBGHOSTTY" >"$WORK/prefix.glsl" || exit 1

run() {  # the model's cases, then each effect's shader as libghostty would compile it
    rm -rf "$WORK/shaders" && mkdir "$WORK/shaders"
    "$WORK/test" "${CASES[@]}" "$WORK/shaders" || return 1
    local failed=0 shader
    for shader in "$WORK"/shaders/cursor-*.glsl; do
        cat "$WORK/prefix.glsl" "$shader" >"$WORK/shader.frag"
        if glslangValidator -V --target-env vulkan1.2 -S frag -o "$WORK/shader.spv" "$WORK/shader.frag" \
            >"$WORK/glslang.log" 2>&1; then
            echo "ok    $(basename "$shader") compiles behind libghostty's prefix"
        else
            echo "FAIL  $(basename "$shader") does not compile: $(grep -m1 ERROR "$WORK/glslang.log")"
            failed=1
        fi
    done
    return $failed
}

build "${SOURCES[@]}" || exit 1
run
status=$?
[ "${1:-}" = "--sabotage" ] || exit $status
[ $status -eq 0 ] || { echo "the check itself fails; nothing to sabotage"; exit 1; }

echo
echo "sabotage: each of these must fail"
sabotage() {  # sabotage <file> <what> <old|||new>
    local broken="$WORK/$(basename "$1")"
    python3 - "$1" "$broken" "$3" <<'PY'
import sys
s = open(sys.argv[1]).read()
old, new = sys.argv[3].split("|||")
if s.count(old) != 1:
    sys.exit("sabotage target found %d times: %r" % (s.count(old), old))
open(sys.argv[2], "w").write(s.replace(old, new))
PY
    [ $? -eq 0 ] || { echo "  could not sabotage: $2"; return 1; }
    local sources=()
    for source in "${SOURCES[@]}"; do
        if [ "$source" = "$1" ]; then sources+=("$broken"); else sources+=("$source"); fi
    done
    build "${sources[@]}" || { echo "  broken source did not build: $2"; return 1; }
    rm -f "$broken"
    if run >"$WORK/out.txt"; then
        echo "  NOT CAUGHT  $2"; return 1
    fi
    echo "  caught      $2: $(grep -m1 FAIL "$WORK/out.txt" | cut -c7-)"
}
ok=0
S=$MODEL/Shortcuts.swift
H=$MODEL/FocusHistory.swift
sabotage $S "⌘W and ⌘Z may be taken" \
    'if modifiers.contains(.cmd), key == "w" || key == "z" { return .off }|||_ = 0' || ok=1
sabotage $S "a key without ⌘ is the app's" \
    'if !modifiers.contains(.cmd) { return .terminal }|||_ = 0' || ok=1
sabotage $S "the macOS's list misses ⌘H" \
    '"cmd+h", "alt+cmd+h"|||"alt+cmd+h"' || ok=1
sabotage $S "Keep's own keys are checked after the terminal's" \
    'if Self.fixed.contains(text) { return .keep }
        if !modifiers.contains(.cmd) { return .terminal }|||if !modifiers.contains(.cmd) { return .terminal }
        if Self.fixed.contains(text) { return .keep }' || ok=1
sabotage $S "opt is not alt" \
    'private static let modifierAliases = ["opt": "alt", "option": "alt"]|||private static let modifierAliases = ["option": "alt"]' || ok=1
sabotage $S "cmd++ has no key" \
    'parts.removeLast(2)
            parts.append("plus")|||_ = 0' || ok=1
sabotage $S "a modifier may be written twice" \
    'guard modifiers.insert(modifier).inserted else { throw Problem.repeated }|||modifiers.insert(modifier)' || ok=1
sabotage $S "the modifiers are drawn in another order" \
    'return Modifier.allCases.filter(modifiers.contains).compactMap { marks[$0] } + [Self.cap(key)]|||return modifiers.sorted { $0.rawValue < $1.rawValue }.compactMap { marks[$0] } + [Self.cap(key)]' || ok=1
sabotage $S "a default taken by another command still answers" \
    'if let own = defaultChord(command), taken[own] != nil { read.chosen[command] = .some(nil) }|||_ = 0' || ok=1
sabotage $S "two commands may be given one key" \
    'if let other = taken[chord] {|||if let other = taken[chord], other == command {' || ok=1
sabotage $S "a command's own key is written to the file" \
    'object[command.id] = chord == defaultChord(command) ? nil : (chord?.text ?? "")|||object[command.id] = chord?.text ?? ""' || ok=1
sabotage $S "a key it may not have is written" \
    'if let chord, refusal(of: chord, for: command) != nil { return object }|||_ = 0' || ok=1
sabotage $S "config.lua's key beats the file's on another command" \
    'return entry.flatMap { key in chosen.values.contains { $0 == key } ? nil : key }|||return entry' || ok=1
sabotage $S "config.lua's keys are left out" \
    'if let entry = lua[command] {|||if let entry = lua[command], false {' || ok=1
sabotage $S "Back has another key" \
    '.focusBack: "alt+cmd+[",|||.focusBack: "ctrl+cmd+[",' || ok=1
sabotage $H "a visit does not cut what lay ahead" \
    'places.removeSubrange((index + 1)...)|||_ = 0' || ok=1
sabotage $H "the place it is at counts again" \
    'if places.indices.contains(index), places[index] == place { return }|||_ = 0' || ok=1
sabotage $H "a step lands where it already is" \
    'if place != shown, alive(place) {|||if alive(place) {' || ok=1
sabotage $H "a step lands on what closed" \
    'if place != shown, alive(place) {|||if place != shown {' || ok=1
sabotage $H "past the limit nothing goes" \
    'if places.count > limit { places.removeFirst(places.count - limit) }|||_ = 0' || ok=1
C=$MODEL/CursorEffect.swift
sabotage $C "a shader names a uniform libghostty does not have" \
    'float left = keepLeft(0.6);|||float left = keepLeft(0.6) * iCursorBlink;' || ok=1
sabotage $C "a shader calls a function nobody wrote" \
    'vec3 colour = keepHue(fract(swept.x * 0.8 + iTime * 0.5));|||vec3 colour = keepRainbow(swept.x);' || ok=1
sabotage $C "a shader compares a vector with a number" \
    'if (iFocus == 0 || iPreviousCursor.w <= 0.0) return 0.0;|||if (iFocus == 0 || iPreviousCursor <= 0.0) return 0.0;' || ok=1
sabotage $C "an effect draws whether or not the cursor jumped" \
    'float left = keepLeft(0.3);
                    if (left <= 0.0 || keepOnCursor(fragCoord)) return;
                    vec2 a = keepCenter(iPreviousCursor), b = keepCenter(iCurrentCursor);|||float left = 1.0;
                    if (keepOnCursor(fragCoord)) return;
                    vec2 a = keepCenter(iPreviousCursor), b = keepCenter(iCurrentCursor);' || ok=1
sabotage $C "the config names the shader with a key libghostty does not read" \
    'return ["custom-shader = \(file.path)"]|||return ["custom-shaders = \(file.path)"]' || ok=1
exit $ok
