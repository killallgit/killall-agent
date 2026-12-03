#!/bin/bash
set -euo pipefail

monitor=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/hall-monitor.sh
fixture=$(mktemp -d)
trap 'rm -rf "$fixture"' EXIT
mkdir -p "$fixture/bin" "$fixture/repo"
export PATH="$fixture/bin:$PATH"
export PI_CALLS="$fixture/calls.jsonl"
export PI_ARGS="$fixture/args.jsonl"
: > "$PI_CALLS"
: > "$PI_ARGS"

cat > "$fixture/bin/pi" <<'PI'
#!/bin/bash
set -euo pipefail
jq -nc --args '$ARGS.positional' -- "$@" >> "$PI_ARGS"
input=$(jq -c .)
input=${input:-'{}'}
file=$(jq -r '.file // "unexpected"' <<< "$input")
printf '%s\n' "$input" >> "$PI_CALLS"
case "${PI_REPLY:-valid}" in
  invalid) printf 'not JSON'; exit 0 ;;
  failed) exit 7 ;;
  invalid-grade) jq -n --arg file "$file" '{file: $file, grade: "Z", reasons: ["Finding"]}'; exit 0 ;;
  empty-reasons) jq -n --arg file "$file" '{file: $file, grade: "B", reasons: []}'; exit 0 ;;
  wrong-file) file=other.rs ;;
esac
if [[ "$file" == 'src/new file.rs' ]]; then
  jq -n --arg file "$file" '{file: $file, grade: "B", reasons: ["Line 1: concrete test finding"]}'
else
  jq -n --arg file "$file" '{file: $file, grade: "A", reasons: []}'
fi
PI
chmod +x "$fixture/bin/pi"

cd "$fixture/repo"
git init -q -b main
git config core.hooksPath /dev/null
git config user.name 'Hall monitor test'
git config user.email 'hall-monitor@example.invalid'
git config commit.gpgsign false
mkdir -p src .beads/hooks .agents/skills/example
for file in src/staged.rs src/unstaged.rs src/deleted.rs src/recreated.rs Cargo.lock package-lock.json .beads/issues.jsonl .beads/hooks/pre-commit .agents/skills/example/SKILL.md; do
  printf 'before\n' > "$file"
done
printf 'ignored.txt\n' > .gitignore
git add .
git commit -qm 'Fixture baseline'

bash "$monitor" > "$fixture/result.json"
if ! jq -e '. == []' "$fixture/result.json" > /dev/null; then
  printf 'FAIL: expected [] for an unchanged tree\n' >&2
  exit 1
fi
test ! -s "$PI_CALLS"
printf 'PASS: unchanged tree returns [] without calling Pi\n'

git switch -qc feature
printf 'committed\n' > src/committed.rs
git add src/committed.rs
git commit -qm 'Fixture branch change'
printf 'staged\n' > src/staged.rs
git add src/staged.rs
printf 'unstaged\n' > src/unstaged.rs
rm src/deleted.rs
git rm -q src/recreated.rs
printf 'recreated\n' > src/recreated.rs
printf 'new\n' > 'src/new file.rs'
printf 'new skill\n' > .agents/skills/example/reference.md
for file in Cargo.lock package-lock.json .beads/issues.jsonl .beads/hooks/pre-commit .agents/skills/example/SKILL.md; do
  printf 'excluded\n' > "$file"
done
printf 'ignored\n' > ignored.txt

bash "$monitor" > "$fixture/result.json" 2> "$fixture/progress"
if ! jq -se 'map(.file) | sort == ["src/committed.rs", "src/deleted.rs", "src/new file.rs", "src/recreated.rs", "src/staged.rs", "src/unstaged.rs"]' "$PI_CALLS" > /dev/null; then
  printf 'FAIL: changed files must be graded exactly once, with exclusions applied\n' >&2
  exit 1
fi
printf 'PASS: discovers all change types exactly once and honors exclusions\n'
diff -u <(jq -sr '"Files to grade:", .[].file' "$PI_CALLS") \
  <(awk '/^Grading / {exit} {print}' "$fixture/progress")
diff -u <(jq -sr '.[].file' "$PI_CALLS") \
  <(awk '/^Grading / {sub(/^Grading /, ""); print}' "$fixture/progress")
printf 'PASS: lists all selected files before grading and retains per-file progress\n'
jq -se 'all(.[]; .[index("--model") + 1] == "openai-codex/gpt-6.1-sol" and .[index("--thinking") + 1] == "medium")' "$PI_ARGS" > /dev/null
printf 'PASS: passes the configured model and effort to every Pi call\n'
jq -e '. == [{file: "src/new file.rs", grade: "B", reasons: ["Line 1: concrete test finding"]}]' "$fixture/result.json" > /dev/null
printf 'PASS: returns only non-A grades in the expected JSON structure\n'
jq -se 'any(.[]; .file == "src/staged.rs" and (.diff | contains("+staged")) and .contents == "staged\n")' "$PI_CALLS" > /dev/null
printf 'PASS: supplies the diff and current file contents\n'

for reply in invalid wrong-file invalid-grade empty-reasons failed; do
  if PI_REPLY="$reply" bash "$monitor" > "$fixture/result.json" 2> "$fixture/error"; then
    printf 'FAIL: accepted %s response\n' "$reply" >&2
    exit 1
  fi
  test ! -s "$fixture/result.json"
  test -s "$fixture/error"
  printf 'PASS: %s response fails without partial JSON output\n' "$reply"
done
