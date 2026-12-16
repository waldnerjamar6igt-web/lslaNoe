#!/usr/bin/env bash
set -euo pipefail

projectRoot=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$projectRoot"

if [ ! -r /etc/os-release ]; then
    echo "无法读取 /etc/os-release，仅支持 Ubuntu 系发行版构建" >&2
    exit 1
fi
# shellcheck disable=SC1091
. /etc/os-release
if [ "${ID:-}" != "ubuntu" ]; then
    echo "仅支持 Ubuntu 系发行版构建（当前 ID=${ID:-unknown}）" >&2
    exit 1
fi

for tool in cargo dpkg-deb dpkg md5sum; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "缺少构建工具: $tool" >&2
        exit 1
    fi
done

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
if [ -z "$version" ]; then
    echo "无法从 Cargo.toml 读取版本" >&2
    exit 1
fi
architecture=$(dpkg --print-architecture)
outputDir="$projectRoot/target/package"
stageDir=$(mktemp -d "${TMPDIR:-/tmp}/lslaNoe-deb-XXXXXX")
chmod 0755 "$stageDir"
trap 'rm -rf "$stageDir"' EXIT

cargo build --release --locked

install -Dm0755 target/release/lslaNoe "$stageDir/usr/bin/lslaNoe"
install -Dm0755 packaging/scripts/start "$stageDir/usr/libexec/lslaNoe/start"
install -Dm0755 packaging/scripts/stop "$stageDir/usr/libexec/lslaNoe/stop"
install -Dm0644 "packaging/systemd/lslaNoe.service" \
    "$stageDir/usr/lib/systemd/system/lslaNoe.service"
install -Dm0644 "packaging/tmpfiles/lslaNoe.conf" \
    "$stageDir/usr/lib/tmpfiles.d/lslaNoe.conf"
install -Dm0644 README.md "$stageDir/usr/share/doc/lsla-noe/README.md"
install -Dm0644 packaging/debian/copyright "$stageDir/usr/share/doc/lsla-noe/copyright"
install -Dm0755 packaging/debian/postinst "$stageDir/DEBIAN/postinst"
install -Dm0755 packaging/debian/prerm "$stageDir/DEBIAN/prerm"
install -Dm0755 packaging/debian/postrm "$stageDir/DEBIAN/postrm"

installedSize=$(du -sk "$stageDir/usr" | cut -f1)
sed \
    -e "s/@VERSION@/${version}/g" \
    -e "s/@ARCH@/${architecture}/g" \
    -e "s/@INSTALLED_SIZE@/${installedSize}/g" \
    packaging/debian/control.in > "$stageDir/DEBIAN/control"
chmod 0644 "$stageDir/DEBIAN/control"

(
    cd "$stageDir"
    find usr -type f -print0 | sort -z | xargs -0 md5sum > DEBIAN/md5sums
)
chmod 0644 "$stageDir/DEBIAN/md5sums"

mkdir -p "$outputDir"
packageFile="$outputDir/lsla-noe_${version}_${architecture}.deb"
dpkg-deb --root-owner-group --build "$stageDir" "$packageFile"
echo "已生成安装包: $packageFile"
