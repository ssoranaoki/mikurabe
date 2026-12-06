#!/usr/bin/env bash
# rpm を1行で作る: scripts/build-rpm.sh
# 材料: git の HEAD（コミット済みの内容）と cargo vendor。~/rpmbuild に作る。
set -euo pipefail

cd "$(dirname "$0")/.."
name=mikurabe
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

for cmd in rpmbuild cargo git xz; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "$cmd がありません。入れてからやり直してください:" >&2
        echo "  sudo dnf install rpm-build cargo rust gcc gtk4-devel libadwaita-devel desktop-file-utils appstream git xz" >&2
        exit 1
    fi
done

top="$HOME/rpmbuild"
mkdir -p "$top"/{SOURCES,SPECS,RPMS,SRPMS,BUILD,BUILDROOT}

if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
    echo "注意: 未コミットの変更があります。rpm には git の HEAD の内容だけが入ります。" >&2
fi

echo "== ソース tar（git archive）"
git archive --format=tar.gz --prefix="$name-$version/" -o "$top/SOURCES/$name-$version.tar.gz" HEAD

echo "== vendor tar（cargo vendor。網が要ります）"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cargo vendor --locked "$work/vendor" >/dev/null
tar -C "$work" -cJf "$top/SOURCES/$name-$version-vendor.tar.xz" vendor

echo "== rpmbuild"
cp "$name.spec" "$top/SPECS/"
rpmbuild --define "_topdir $top" -bb "$top/SPECS/$name.spec"

rpm=$(ls -t "$top"/RPMS/*/"$name-$version"-*.rpm | head -1)
echo
echo "できました: $rpm"
echo "入れるには:"
echo "  sudo dnf install $rpm"
