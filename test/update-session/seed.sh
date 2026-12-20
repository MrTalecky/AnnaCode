#!/bin/bash
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
test -x node_modules/.bin/vite
W="$(mktemp -d /private/tmp/anna-update.XXXXXX)"
echo "Isolated trial directory: $W"
export CARGO_TARGET_DIR="$W/target" MACOSX_DEPLOYMENT_TARGET=11.0
mkdir "$W"/{home,naval,update,src38}
gh release download v0.1.38 -R MrTalecky/AnnaCode -p AnnaCode.app.tar.gz -D "$W/update"
( cd "$W/update"
  echo 'd5aea429f8b77c23249da699f3d4771706d159425b324e8ae87c8fb289a46c53  AnnaCode.app.tar.gz' | shasum -a 256 -c -
  tar -xzf AnnaCode.app.tar.gz
  codesign --verify --deep --strict AnnaCode.app
)
git archive 0e9bea8 | tar -xf - -C "$W/src38"
ln -s "$PWD/node_modules" "$W/src38/node_modules"
cp test/update-session/seed.js "$W/src38/ui/"
cp "$W/update/AnnaCode.app/Contents/Resources/resources/optimization/runtime.tar.gz" "$W/src38/src-tauri/resources/optimization/"
cd "$W/src38"
sed -i '' 's|/main.tsx|/seed.js|g' ui/index.html
sed -i '' 's/tauri::generate_handler!\[/tauri::generate_handler![qa_stage,/' src-tauri/src/main.rs
cat >>src-tauri/src/main.rs <<'RUST'

#[tauri::command]
fn qa_stage(status:String, app:tauri::AppHandle)->String{
    eprintln!("SEED {status}");
    if status!="start" {app.exit(if status.starts_with("seeded"){0}else{2});}
    std::env::var("MEMORY_PROJECT").unwrap()
}
RUST
node_modules/.bin/vite build >"$W/vite" 2>&1
cargo build --locked -p annacode --bin annacode >"$W/buildseed" 2>&1
ditto "$W/update/AnnaCode.app" "$W/seed.app"
ditto "$W/target/debug/annacode" "$W/seed.app/Contents/MacOS/annacode"
codesign --force --sign - --entitlements src-tauri/Entitlements.plist "$W/seed.app"
cd "$W"
echo Before >naval/marker.txt
HOME="$W/home" CFFIXED_USER_HOME="$W/home" MEMORY_PROJECT="$W/naval" "$W/seed.app/Contents/MacOS/annacode" >"$W/seedlog" 2>&1
