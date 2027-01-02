set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$here}
${PRANISH:-pranish} build "$here/kernel.pn" --bare -o "$out/kernel.c"
${CC:-zig cc -target aarch64-freestanding-none} -O1 -ffreestanding -nostdlib -mstrict-align -fno-builtin \
  -fno-stack-protector -fno-sanitize=all -I "$here" -T "$here/link.ld" "$out/kernel.c" "$here/board.c" -o "$out/kernel.elf"
