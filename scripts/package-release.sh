#!/usr/bin/env bash
set -euo pipefail

target="${1:?usage: package-release.sh TARGET}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
binary="cardcraft-prototype"
archive_extension="tar.gz"

if [[ "$target" == *-windows-* ]]; then
    binary="${binary}.exe"
    archive_extension="zip"
fi

package="cardcraft-prototype-v${version}-${target}"
package_root="target/release-package"
staging="${package_root}/${package}"

rm -rf -- "$staging"
mkdir -p "$staging" dist
cp "target/${target}/release/${binary}" "$staging/"
cp README.md RELEASE_NOTES.md LICENSE-MIT "$staging/"
cp -R examples/home-systems-stack "$staging/home-systems-stack"
cp -R examples/demo-stack "$staging/relay-demo-stack"

if [[ "$archive_extension" == "zip" ]]; then
    powershell.exe -NoProfile -Command \
        "Compress-Archive -Path '${staging}' -DestinationPath 'dist/${package}.zip' -Force"
else
    tar -czf "dist/${package}.tar.gz" -C "$package_root" "$package"
fi
