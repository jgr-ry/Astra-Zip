#!/bin/sh
# Rebuilds the disc image fixtures used by tests/iso.rs.
# Needs genisoimage and udftools (mkudffs); run from this folder.
# The images are mostly zeros and compress to a few KB in git.
set -eu
export TZ=UTC SOURCE_DATE_EPOCH=1709208000
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

stamp() { find "$1" -exec touch -h -d '2024-02-29 12:00:00 UTC' {} +; }

# Shared by every image: plain ASCII names.
basic="$work/basic"
mkdir -p "$basic/docs" "$basic/empty"
printf 'Astra Zip ISO\n' >"$basic/readme.txt"
printf 'sin extension\n' >"$basic/noext"
i=0
while [ $i -lt 100 ]; do printf '# Notas\n'; i=$((i + 1)); done >"$basic/docs/notes.md"
# 5000 bytes of (i * 7 + 3) % 251
python3 -c 'import sys; sys.stdout.buffer.write(bytes((i * 7 + 3) % 251 for i in range(5000)))' >"$basic/docs/data.bin"
stamp "$basic"

# Joliet and UDF: Unicode and long names too.
full="$work/full"
cp -a "$basic" "$full"
printf 'テスト\n' >"$full/docs/日本語.txt"
printf 'largo\n' >"$full/un nombre de archivo bastante largo, más de sesenta y cuatro caracteres.txt"
stamp "$full"

# Rock Ridge: a symbolic link and a tree deeper than ISO 9660 allows
# (genisoimage relocates it with RE/CL entries).
rr="$work/rr"
cp -a "$full" "$rr"
mkdir -p "$rr/a/b/c/d/e/f/g/h/i"
printf 'deep\n' >"$rr/a/b/c/d/e/f/g/h/i/deep.txt"
ln -s readme.txt "$rr/link"
stamp "$rr"

gen() { genisoimage -quiet -input-charset utf-8 -V ASTRA "$@"; }
gen -o plain.iso "$basic"
gen -J -joliet-long -o joliet.iso "$full"
gen -R -J -joliet-long -o rockridge.iso "$rr"
gen -udf -J -joliet-long -o udf-bridge.iso "$full"

# Empty UDF file systems for the partition kinds and block sizes.
udf() {
	out=$1
	size=$2
	shift 2
	rm -f "$out"
	truncate -s "$size" "$out"
	mkudffs --label=ASTRA --uuid=0123456789abcdef "$@" "$out" >/dev/null
}
# Write-once (BD-R) with a Virtual Allocation Table; a real disc ends at
# the VAT, so cut the image there.
udf udf-vat.img 3M --media-type=bdr --udfrev=2.60
truncate -s $((320 * 2048)) udf-vat.img
udf udf-sparable.img 3M --media-type=cdrw
udf udf-512.img 600K --media-type=hd --blocksize=512
udf udf-4096.img 1200K --media-type=hd --blocksize=4096
