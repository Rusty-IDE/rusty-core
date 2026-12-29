#!/bin/sh
# Makes the Linux and Windows libraries again. Needs clang, and the linker that comes with Rust.
set -e
cd "$(dirname "$0")"
out=$(mktemp -d)
linker=$(find "$(rustc --print sysroot)" -name rust-lld | head -1)
compile() { # target, result, further options
    target=$1 result=$2
    shift 2
    clang -target "$target" -O1 -ffreestanding -fno-stack-protector -fno-asynchronous-unwind-tables \
        -fno-ident "$@" -c greet.c -o "$out/$result.o"
}
compile x86_64-unknown-linux-gnu linux_x86_64 -fPIC
compile aarch64-unknown-linux-gnu linux_arm64 -fPIC
compile x86_64-pc-windows-msvc windows_x86_64 -fshort-wchar
for name in linux_x86_64 linux_arm64; do
    "$linker" -flavor gnu -shared --strip-all -z max-page-size=4096 "$out/$name.o" -o "$name.so"
done
printf 'LIBRARY msvcrt.dll\nEXPORTS\n putchar\n puts\n' > "$out/c.def"
"$linker" -flavor link /lib "/def:$out/c.def" /machine:x64 "/out:$out/c.lib"
"$linker" -flavor link /dll /noentry /nodefaultlib /Brepro "$out/windows_x86_64.o" "$out/c.lib" \
    "/implib:$out/w.lib" /out:windows_x86_64.dll
rm -r "$out"
