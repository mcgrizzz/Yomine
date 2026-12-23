#!/usr/bin/env bash
# Build a Windows Yomine for testing from this checkout, uncommitted changes included. Run it in WSL.
set -euo pipefail
cd "$(dirname "$0")/../.."

box="$(wslpath "$(cmd.exe /d /c 'echo %LOCALAPPDATA%' 2>/dev/null | tr -d '\r')")/yomine-app-test"
copy="$HOME/.cache/yomine-app-test"
mkdir -p "$box" "$copy"
rsync -a --delete --filter=':- .gitignore' --exclude=.git --exclude=/src-tauri/gen ./ "$copy/"
cd "$copy"

# A lost or damaged settings file sends Yomine to its default ports, where the real Anki listens.
change() {
	grep -qF "$2" "$1" || { echo "$1 no longer has '$2'. Update tests/app/build.sh." >&2; exit 1; }
	sed -i "s|$2|$3|" "$1"
}
change src/core/settings.rs 'NonZeroU16::new(8765).unwrap(),' 'NonZeroU16::new(18765).unwrap(),'
change src/core/settings.rs 'port: 8766' 'port: 18766'
change src/core/settings.rs '127.0.0.1:19633' '127.0.0.1:18765'
change src/anki/tsunagi.rs 'DEFAULT_PORT: u16 = 7777' 'DEFAULT_PORT: u16 = 18777'

(cd src-tauri/ui && pnpm install --frozen-lockfile --silent && pnpm build --logLevel error >/dev/null)

export CARGO_TARGET_DIR="$box/target" WSLENV="${WSLENV:+$WSLENV:}CARGO_TARGET_DIR/p"
# `tauri/custom-protocol` puts the built page in the app. Without it the app wants a dev server.
cargo.exe build --release -j "${JOBS:-8}" -p yomine-tauri --features tauri/custom-protocol
cp "$box/target/release/yomine-tauri.exe" "$box/yomine-app-test.exe"
echo "Built $box/yomine-app-test.exe"
