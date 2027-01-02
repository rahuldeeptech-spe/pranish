#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
level=${1:-smoke}
logs=$(mktemp -d)
export PRANISH_HOME="$logs/home"
failed=0
names=()
pids=()

begin() {
  local name=$1
  shift
  ("$@") >"$logs/$name" 2>&1 &
  pids+=($!)
  names+=("$name")
}

finish() {
  local i
  for i in "${!pids[@]}"; do
    if wait "${pids[$i]}"; then
      echo "ok    ${names[$i]}  $(grep -E 'test result|bad$|KB after' "$logs/${names[$i]}" | tail -1)"
    else
      failed=1
      echo "FAIL  ${names[$i]}"
      tail -40 "$logs/${names[$i]}"
    fi
  done
  pids=()
  names=()
}

build() {
  (cd compiler && cargo build --release) 2>&1 | tee "$logs/warnings"
  ! grep -qE '^(warning|error)' "$logs/warnings"
}

suite() { (cd compiler && cargo test --release); }
merged() { ! grep -rnE '^(<<<<<<<|\|\|\|\|\|\|\||>>>>>>>)' compiler/src compiler/std compiler/runtime docs examples spec tools; }
extension() { node editors/vscode/test.js "$PWD/compiler/target/release/pranish"; }
suite_clang() { (cd compiler && CC=clang PRANISH_TEST_SANITIZE="" cargo test --release --target-dir target/clang); }
fuzz() { python3 "compiler/fuzz/$1.py" "$2"; }
clean_copy() {
  local copy=$logs/copy
  mkdir "$copy"
  tar --exclude=target --exclude=.git -cf - . | tar -xf - -C "$copy"
  (cd "$copy/compiler" && cargo build --release && ./target/release/pranish run ../examples/hello.pn)
}

case $level in
  smoke | verify | recheck) ;;
  *) echo "usage: tools/check.sh smoke|verify|recheck"; exit 2 ;;
esac

begin build build
begin comments python3 tools/no_comments.py
begin merged merged
finish
[ $failed = 0 ] || exit 1
begin suite suite
begin guide python3 tools/guide.py
begin lsp-diagnostics python3 tools/test_lsp_diagnostics.py
if command -v node >/dev/null; then begin extension extension; else echo "skip  extension: install node"; fi
if python3 -c 'import lark' 2>/dev/null; then begin grammar python3 spec/check.py; else echo "skip  grammar: pip install lark"; fi
finish

if [ "$level" != smoke ]; then
  seconds=60
  [ "$level" = recheck ] && seconds=${FUZZ_SECONDS:-1800}
  if [ "$(uname)" = Linux ] && command -v clang >/dev/null; then begin suite-clang suite_clang; fi
  begin fuzz-numbers fuzz numbers "$seconds"
  begin fuzz-ownership fuzz ownership "$seconds"
  begin fuzz-broken fuzz broken "$seconds"
  begin steady python3 compiler/fuzz/steady.py
  finish
fi

if [ "$level" = recheck ]; then
  begin clean-copy clean_copy
  finish
  python3 compiler/bench/run.py || failed=1
fi

rm -rf "$logs"
[ $failed = 0 ] && echo "$level passed"
exit $failed
