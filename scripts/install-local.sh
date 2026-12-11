#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
prefix="${PREFIX:-${HOME}/.local}"
data_home="${XDG_DATA_HOME:-${prefix}/share}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "${repo_root}/Cargo.toml" | head -n 1)"
bundle="${prefix}/lib/cardcraft-prototype/${version}"
executable="${bundle}/cardcraft-prototype"
command_path="${prefix}/bin/cardcraft-prototype"
desktop_file="${data_home}/applications/io.github.MoTechnicalities.CardCraftPrototype.desktop"
icon_file="${data_home}/icons/hicolor/256x256/apps/cardcraft-prototype.png"

cargo build --manifest-path "${repo_root}/Cargo.toml" --release --locked

install -d \
    "${bundle}" \
    "${prefix}/bin" \
    "${data_home}/applications" \
    "${data_home}/icons/hicolor/256x256/apps"
install -m 755 "${repo_root}/target/release/cardcraft-prototype" "${executable}"
install -m 644 \
    "${repo_root}/README.md" \
    "${repo_root}/RELEASE_NOTES.md" \
    "${repo_root}/LICENSE-MIT" \
    "${bundle}/"

rm -rf -- "${bundle}/home-systems-stack" "${bundle}/relay-demo-stack"
cp -R "${repo_root}/examples/home-systems-stack" "${bundle}/home-systems-stack"
cp -R "${repo_root}/examples/demo-stack" "${bundle}/relay-demo-stack"
ln -sfn "${executable}" "${command_path}"

install -m 644 "${repo_root}/packaging/cardcraft-prototype.png" "${icon_file}"
sed "s|@EXECUTABLE@|${command_path}|g" \
    "${repo_root}/packaging/io.github.MoTechnicalities.CardCraftPrototype.desktop.in" \
    > "${desktop_file}"
chmod 644 "${desktop_file}"

if command -v desktop-file-validate >/dev/null 2>&1; then
    desktop-file-validate "${desktop_file}"
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "${data_home}/applications"
fi

"${command_path}" --validate
printf 'Installed CardCraft Prototype %s\nCommand: %s\nLauncher: %s\n' \
    "${version}" "${command_path}" "${desktop_file}"
