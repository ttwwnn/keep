#!/usr/bin/env bash
#
# The FreeBSD 14 build, from a Mac, in one command: keepd and the keep client for a server (docs/remoto.md), to go
# there with `keep host instalar srv --de dist/freebsd-<arch>`.
#
#   tools/build-freebsd.sh            # both architectures
#   tools/build-freebsd.sh x86_64     # just one
#
# No FreeBSD box is needed to *build*: Zig 0.16 carries FreeBSD's libc, builds libghostty-vt from the pinned ghostty
# (vendor/build-vt.sh) and links the Rust, whose standard library for both targets comes from rustup. The Zig target
# names the release, `<arch>-freebsd.14.0`. OpenSSL, the TLS of keep-ia there, is compiled from source
# (`openssl-vendido`; it takes perl and make, which a Mac has).
#
# Proving it takes FreeBSD: copy dist/freebsd-<arch> there and run `./keepd --version` and `./keep --version`.
set -euo pipefail
cd "$(dirname "$0")/.."

command -v zig >/dev/null || { echo "zig is required (0.16.0)"; exit 1; }

ARCHES=${1:-"x86_64 aarch64"}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
# The archiver and its index for the C of mlua and OpenSSL: Zig's, which read the target's objects (the ranlib of a
# Mac drops ELF members, and OpenSSL's archives came out empty).
printf '#!/bin/sh\nexec zig ar "$@"\n' >"$WORK/ar"
printf '#!/bin/sh\nexec zig ranlib "$@"\n' >"$WORK/ranlib"
chmod 755 "$WORK/ar" "$WORK/ranlib"
for ARCH in $ARCHES; do
    ZIG_TARGET="$ARCH-freebsd.14.0"
    VENDOR="vendor/libghostty-vt-freebsd-$ARCH"
    [ -f "$VENDOR/libghostty-vt.a" ] || ./vendor/build-vt.sh "$ZIG_TARGET" "$VENDOR"
    TARGET="$ARCH-unknown-freebsd"
    rustup target list --installed | grep -qx "$TARGET" || rustup target add "$TARGET"
    # Zig as the C compiler and the linker. The `--target=<rust triple>` the cc crate adds is dropped: Zig names the
    # target its own way, given here; so is the erratum fix rustc asks of the linker on aarch64, which Zig refuses.
    cat >"$WORK/cc-$ARCH" <<EOF
#!/bin/sh
for a; do shift; case \$a in --target=* | -Wl,--fix-cortex-a53-843419) ;; *) set -- "\$@" "\$a" ;; esac; done
exec zig cc -target $ZIG_TARGET "\$@"
EOF
    chmod 755 "$WORK/cc-$ARCH"
    # Libraries the libc crate names for FreeBSD that are FreeBSD's own, beside its libc, and Zig does not carry: empty
    # ones to link against. The link is --as-needed, so nothing of them is recorded in the binaries; a symbol really
    # wanted from one would fail the link here, not run there.
    STUBS="$WORK/stubs-$ARCH"
    mkdir -p "$STUBS"
    : >"$WORK/vazio.c"
    for lib in kvm memstat procstat devstat; do
        zig cc -target "$ZIG_TARGET" -shared -o "$STUBS/lib$lib.so" "$WORK/vazio.c"
    done
    VAR=$(printf %s "$TARGET" | tr 'a-z-' 'A-Z_')
    echo "==> building keep + keepd for $TARGET"
    env "CARGO_TARGET_${VAR}_LINKER=$WORK/cc-$ARCH" "CARGO_TARGET_${VAR}_RUSTFLAGS=-L native=$STUBS" \
        "CC_${TARGET//-/_}=$WORK/cc-$ARCH" "AR_${TARGET//-/_}=$WORK/ar" "RANLIB_${TARGET//-/_}=$WORK/ranlib" \
        cargo build --release --target "$TARGET" -p keep -p keepd --features keep-ia/openssl-vendido
    DIST="dist/freebsd-$ARCH"
    mkdir -p "$DIST"
    cp "target/$TARGET/release/keep" "target/$TARGET/release/keepd" "$DIST/"
    echo "==> $DIST"
done
