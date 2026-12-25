#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CLASSIFIER="$SCRIPT_DIR/classify-changes.sh"
# shellcheck source=.github/scripts/classify-changes.sh
source "$CLASSIFIER"

TMP_ROOT="$(mktemp -d)"
trap 'rm -rf "$TMP_ROOT"' EXIT

assert_eq() {
  local label="$1" got="$2" want="$3"
  if [[ "$got" != "$want" ]]; then
    echo "FAIL: $label (got=$got want=$want)" >&2
    exit 1
  fi
}

assert_paths() {
  local label="$1" want="$2"
  shift 2
  local list_file="$TMP_ROOT/list"
  : > "$list_file"
  local p
  for p in "$@"; do
    printf '%s\0' "$p" >> "$list_file"
  done
  assert_eq "$label" "$(classify_stream "$list_file")" "$want"
}

git_clean() {
  git -c commit.gpgsign=false -c core.hooksPath=/dev/null "$@"
}

run_classifier_in() {
  local dir="$1" event="$2" checkout="$3" base="$4" head="$5"
  local out_file="$TMP_ROOT/github_output"
  : > "$out_file"
  (
    cd "$dir"
    GITHUB_OUTPUT="$out_file" EVENT_NAME="$event" CHECKOUT_OUTCOME="$checkout" \
      BASE_SHA="$base" HEAD_SHA="$head" bash "$CLASSIFIER"
  )
  cat "$out_file"
}

test_stream_allowlist() {
  local empty_file="$TMP_ROOT/empty"
  : > "$empty_file"
  assert_eq "empty stream fails closed" "$(classify_stream "$empty_file")" "true"
  assert_eq "empty formula stream fails closed" "$(classify_formula "$empty_file")" "true"
  local formula_list="$TMP_ROOT/formula_list"
  printf '%s\0' "docs/CLI.md" "Formula/apollinaire.rb" > "$formula_list"
  assert_eq "mixed docs and Formula sets formula=true" "$(classify_formula "$formula_list")" "true"
  printf '%s\0' ".github/workflows/checks.yml" > "$formula_list"
  assert_eq "checks.yml sets formula=true" "$(classify_formula "$formula_list")" "true"
  printf '%s\0' "docs/../Formula/apollinaire.rb" > "$formula_list"
  assert_eq "unsafe path sets formula=true" "$(classify_formula "$formula_list")" "true"
  printf '%s\0' "docs/CLI.md" "src/lib.rs" > "$formula_list"
  assert_eq "docs and src sets formula=false" "$(classify_formula "$formula_list")" "false"
  assert_paths "allowed docs" "false" llms.txt SECURITY.md docs/CLI.md docs/VALIDATION.md \
    .github/assets/banner.svg .github/assets/badges/slsa.svg
  assert_paths "formula-only skips code jobs" "false" Formula/apollinaire.rb
  assert_paths "formula plus docs skips code jobs" "false" docs/CLI.md Formula/apollinaire.rb
  assert_paths "mixed docs and code" "true" llms.txt src/lib.rs
  assert_paths "formula plus code runs full CI" "true" Formula/apollinaire.rb src/lib.rs
  assert_paths "formula plus extra formula runs full CI" "true" Formula/apollinaire.rb Formula/other.rb
  local p
  for p in README.md web/THIRD_PARTY_NOTICES.txt Formula/other.rb Formula/sub/apollinaire.rb \
    formula/apollinaire.rb Cargo.toml .github/workflows/checks.yml .github/scripts/classify-changes.sh; do
    assert_paths "excluded $p" "true" "$p"
  done
}

test_stream_unsafe_paths() {
  local p
  for p in "" "/llms.txt" "llms.txt/" "docs//a.md" "docs/../src/lib.rs" \
    "docs/./a.md" "docs/con.md" "docs/CON.md" ".github/assets/con.svg" \
    ".github/assets/aux/a.svg" "docs/prn.md" "docs/nul.md" \
    "docs/conin\$.md" "docs/CONOUT\$.md" "docs/com0.md" "docs/lpt0.md" \
    "docs/com1.md" "docs/LPT9.md" "docs/con .md" \
    $'docs/com\xc2\xb9.md' $'.github/assets/lpt\xc2\xb2.svg' $'docs/com\xc2\xb3.md' \
    "docs/dir./a.md" "docs/dir /a.md" "docs/a.md " \
    ".github/assets/a:b.svg" ".github/assets/a<b.svg" ".github/assets/a>b.svg" \
    '.github/assets/a"b.svg' '.github/assets/a\b.svg' ".github/assets/a|b.svg" \
    ".github/assets/a?b.svg" ".github/assets/a*b.svg" \
    $'docs/a\nb.md' $'docs/a\rb.md' $'docs/a\tb.md' \
    $'docs/a\x01b.md' $'docs/a\x7fb.md'; do
    assert_paths "unsafe path rejected" "true" "$p"
  done
}

init_fixture_repo() {
  local repo="$1"
  mkdir -p "$repo/docs" "$repo/src" "$repo/Formula"
  git_clean -C "$repo" init -q -b master
  git_clean -C "$repo" config user.email test@example.com
  git_clean -C "$repo" config user.name Test
  echo "base" > "$repo/docs/CLI.md"
  echo "base" > "$repo/README.md"
  echo "base" > "$repo/Formula/apollinaire.rb"
  echo "base" > "$repo/src/lib.rs"
  git_clean -C "$repo" add .
  git_clean -C "$repo" commit -q -m "base"
  git_clean -C "$repo" rev-parse HEAD
}

test_git_error_paths() {
  local repo="$1" base_sha="$2"
  local both_true=$'code=true\nformula=true'
  assert_eq "push event" "$(run_classifier_in "$repo" push skipped "" "")" "$both_true"
  assert_eq "workflow_dispatch" "$(run_classifier_in "$repo" workflow_dispatch skipped "" "")" "$both_true"
  assert_eq "checkout failure" "$(run_classifier_in "$repo" pull_request failure "" "")" "$both_true"
  assert_eq "non-git dir" "$(run_classifier_in "$TMP_ROOT" pull_request success "$base_sha" "$base_sha")" "$both_true"
  assert_eq "invalid sha" "$(run_classifier_in "$repo" pull_request success deadbeef cafebabe)" "$both_true"

  git_clean -C "$repo" checkout -q -b pr-empty "$base_sha"
  git_clean -C "$repo" commit -q --allow-empty -m "empty"
  local empty_sha
  empty_sha="$(git_clean -C "$repo" rev-parse HEAD)"
  assert_eq "empty commit" "$(run_classifier_in "$repo" pull_request success "$base_sha" "$empty_sha")" "$both_true"
}

test_git_diff_paths() {
  local repo="$1" base_sha="$2"
  git_clean -C "$repo" checkout -q -b pr-cherry "$base_sha"
  echo "same code" >> "$repo/src/lib.rs"
  echo "doc edit" >> "$repo/docs/CLI.md"
  git_clean -C "$repo" commit -q -am "code and doc"
  local pr_cherry moved_base pr_doc pr_readme pr_formula
  pr_cherry="$(git_clean -C "$repo" rev-parse HEAD)"

  git_clean -C "$repo" checkout -q master
  echo "same code" >> "$repo/src/lib.rs"
  git_clean -C "$repo" commit -q -am "master got code"
  moved_base="$(git_clean -C "$repo" rev-parse HEAD)"

  git_clean -C "$repo" checkout -q -b merge-cherry "$moved_base"
  git_clean -C "$repo" merge -q --no-ff pr-cherry -m "merge cherry"
  assert_eq "cherry-pick merge catches code" "$(run_classifier_in "$repo" pull_request success "$moved_base" "$pr_cherry")" $'code=true\nformula=false'

  git_clean -C "$repo" checkout -q -b pr-doc "$base_sha"
  echo "only doc" >> "$repo/docs/CLI.md"
  git_clean -C "$repo" commit -q -am "only doc"
  pr_doc="$(git_clean -C "$repo" rev-parse HEAD)"
  assert_eq "fallback docs-only" "$(run_classifier_in "$repo" pull_request success "$base_sha" "$pr_doc")" $'code=false\nformula=false'

  git_clean -C "$repo" checkout -q -b merge-doc "$moved_base"
  git_clean -C "$repo" merge -q --no-ff pr-doc -m "merge doc"
  assert_eq "merge docs-only onto moved master" "$(run_classifier_in "$repo" pull_request success "$moved_base" "$pr_doc")" $'code=false\nformula=false'

  git_clean -C "$repo" checkout -q -b pr-readme "$base_sha"
  echo "readme edit" >> "$repo/README.md"
  git_clean -C "$repo" commit -q -am "readme edit"
  pr_readme="$(git_clean -C "$repo" rev-parse HEAD)"
  assert_eq "README.md runs full CI" "$(run_classifier_in "$repo" pull_request success "$base_sha" "$pr_readme")" $'code=true\nformula=false'

  git_clean -C "$repo" checkout -q -b pr-formula "$base_sha"
  echo "# formula" >> "$repo/Formula/apollinaire.rb"
  git_clean -C "$repo" commit -q -am "formula edit"
  pr_formula="$(git_clean -C "$repo" rev-parse HEAD)"
  assert_eq "Formula/apollinaire.rb runs formula CI only" "$(run_classifier_in "$repo" pull_request success "$base_sha" "$pr_formula")" $'code=false\nformula=true'

  git_clean -C "$repo" checkout -q -b pr-formula-other "$base_sha"
  echo "# extra" > "$repo/Formula/other.rb"
  git_clean -C "$repo" add Formula/other.rb
  git_clean -C "$repo" commit -q -m "extra formula"
  local pr_formula_other
  pr_formula_other="$(git_clean -C "$repo" rev-parse HEAD)"
  assert_eq "unexpected Formula/ file runs full CI" "$(run_classifier_in "$repo" pull_request success "$base_sha" "$pr_formula_other")" $'code=true\nformula=true'
}

test_stream_allowlist
test_stream_unsafe_paths
FIXTURE_REPO="$TMP_ROOT/repo"
BASE_COMMIT="$(init_fixture_repo "$FIXTURE_REPO")"
test_git_error_paths "$FIXTURE_REPO" "$BASE_COMMIT"
test_git_diff_paths "$FIXTURE_REPO" "$BASE_COMMIT"
echo "classify-changes tests passed"
