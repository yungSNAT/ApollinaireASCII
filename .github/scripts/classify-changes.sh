#!/usr/bin/env bash
set -euo pipefail

# Classifies pull-request diffs for .github/workflows/checks.yml.
# Emits code=false only when every changed path is a verified non-tested doc or
# Formula/apollinaire.rb (tested and measured by the homebrew job) with a
# Windows-safe path; every error, unknown event or unsafe path emits code=true.

is_windows_reserved_stem() {
  local stem="$1"
  while [[ "$stem" == *' ' ]]; do
    stem="${stem% }"
  done
  case "${stem^^}" in
    CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|COM[0-9]|LPT[0-9]) return 0 ;;
    *) return 1 ;;
  esac
}

is_safe_segment() {
  local seg="$1"
  local LC_ALL=C
  if [[ -z "$seg" || "$seg" == "." || "$seg" == ".." ]]; then
    return 1
  fi
  if [[ ! "$seg" =~ ^[A-Za-z0-9._-]+$ || "$seg" == *'.' ]]; then
    return 1
  fi
  if is_windows_reserved_stem "${seg%%.*}"; then
    return 1
  fi
  return 0
}

is_safe_path() {
  local path="$1"
  local seg
  local -a segments
  if [[ -z "$path" || "$path" == /* || "$path" == */ || "$path" == *//* ]]; then
    return 1
  fi
  case "$path" in
    *[[:cntrl:]]*|*'<'*|*'>'*|*':'*|*'"'*|*"\\"*|*'|'*|*'?'*|*'*'*)
      return 1
      ;;
  esac
  IFS='/' read -r -a segments <<< "$path"
  for seg in "${segments[@]}"; do
    if ! is_safe_segment "$seg"; then
      return 1
    fi
  done
  return 0
}

# README.md is verified by tests/integration/readme.rs, web/THIRD_PARTY_NOTICES.txt by
# tests/notices.rs, extra Formula/ files by full CI, and .github/scripts/ by CI,
# so they all stay out of this allowlist. Formula/apollinaire.rb is handled
# separately in classify_stream so formula-only PRs run homebrew and coverage
# without the Rust/browser jobs.
is_allowed_doc() {
  case "$1" in
    llms.txt|SECURITY.md|CONTRIBUTING.md|AGENTS.md|CITATION.cff|NOTICE|LICENSE.md|THIRD_PARTY_NOTICES.md|docs/*.md|.github/assets/*.svg)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

collect_diff() {
  local out_file="$1"
  if git rev-parse --verify -q HEAD^2 >/dev/null 2>&1; then
    git diff --no-renames --name-only -z HEAD^1 HEAD > "$out_file" 2>/dev/null &&
      git diff --no-renames --name-only -z HEAD^1...HEAD^2 >> "$out_file" 2>/dev/null
    return $?
  fi
  if [[ -n "${BASE_SHA:-}" && -n "${HEAD_SHA:-}" ]]; then
    git diff --no-renames --name-only -z "${BASE_SHA}...${HEAD_SHA}" > "$out_file" 2>/dev/null
    return $?
  fi
  return 1
}

classify_stream() {
  local list_file="$1"
  local files=0
  local path
  local LC_ALL=C
  while IFS= read -r -d '' path; do
    files=$((files + 1))
    if ! is_safe_path "$path" || { ! is_allowed_doc "$path" && [[ "$path" != "Formula/apollinaire.rb" ]]; }; then
      echo "true"
      return 0
    fi
  done < "$list_file"
  if [[ "$files" -eq 0 ]]; then
    echo "true"
    return 0
  fi
  echo "false"
}

classify_formula() {
  local list_file="$1"
  local files=0
  local path
  local LC_ALL=C
  while IFS= read -r -d '' path; do
    files=$((files + 1))
    if ! is_safe_path "$path" || [[ "$path" == Formula/* || "$path" == ".github/workflows/checks.yml" ]]; then
      echo "true"
      return 0
    fi
  done < "$list_file"
  if [[ "$files" -eq 0 ]]; then
    echo "true"
    return 0
  fi
  echo "false"
}

# Paths provably independent of the native apollinaire binary's code-export,
# editor-integration and Mermaid-corpus jobs. Everything else (including src/,
# Cargo.*, rust-toolchain* and .github/workflows/) fails closed to true.
is_non_binary_path() {
  local path="$1"
  if is_allowed_doc "$path"; then
    return 0
  fi
  case "$path" in
    Formula/apollinaire.rb|README.md|web/*|apollinaire-ratatui/*)
      return 0
      ;;
    *)
      return 1
      ;;
  esac
}

classify_code_exports() {
  local list_file="$1"
  local files=0
  local path
  local LC_ALL=C
  while IFS= read -r -d '' path; do
    files=$((files + 1))
    if ! is_safe_path "$path"; then
      echo "true"
      return 0
    fi
    if is_non_binary_path "$path" || [[ "$path" == editors/* ]]; then
      continue
    fi
    if [[ "$path" == tests/* && "$path" != tests/code_exports/* && "$path" != "tests/conpty.rs" ]]; then
      continue
    fi
    echo "true"
    return 0
  done < "$list_file"
  if [[ "$files" -eq 0 ]]; then
    echo "true"
    return 0
  fi
  echo "false"
}

classify_editors() {
  local list_file="$1"
  local files=0
  local path
  local LC_ALL=C
  while IFS= read -r -d '' path; do
    files=$((files + 1))
    if ! is_safe_path "$path"; then
      echo "true"
      return 0
    fi
    if is_non_binary_path "$path" || [[ "$path" == tests/* ]]; then
      continue
    fi
    echo "true"
    return 0
  done < "$list_file"
  if [[ "$files" -eq 0 ]]; then
    echo "true"
    return 0
  fi
  echo "false"
}

classify_mermaid_corpus() {
  local list_file="$1"
  local files=0
  local path
  local LC_ALL=C
  while IFS= read -r -d '' path; do
    files=$((files + 1))
    if ! is_safe_path "$path"; then
      echo "true"
      return 0
    fi
    if is_non_binary_path "$path" || [[ "$path" == editors/* || "$path" == tests/* ]]; then
      continue
    fi
    echo "true"
    return 0
  done < "$list_file"
  if [[ "$files" -eq 0 ]]; then
    echo "true"
    return 0
  fi
  echo "false"
}

TMP_DIFF=""
cleanup_tmp() {
  if [[ -n "$TMP_DIFF" ]]; then
    rm -f "$TMP_DIFF"
    TMP_DIFF=""
  fi
}

main() {
  local out="${GITHUB_OUTPUT:?GITHUB_OUTPUT must be set}"
  if [[ "${EVENT_NAME:-}" != "pull_request" || "${CHECKOUT_OUTCOME:-}" != "success" ]]; then
    {
      echo "code=true"
      echo "formula=true"
      echo "code_exports=true"
      echo "editors=true"
      echo "mermaid_corpus=true"
    } >> "$out"
    return 0
  fi
  TMP_DIFF="$(mktemp)"
  trap cleanup_tmp RETURN
  if ! collect_diff "$TMP_DIFF"; then
    {
      echo "code=true"
      echo "formula=true"
      echo "code_exports=true"
      echo "editors=true"
      echo "mermaid_corpus=true"
    } >> "$out"
    return 0
  fi
  {
    echo "code=$(classify_stream "$TMP_DIFF")"
    echo "formula=$(classify_formula "$TMP_DIFF")"
    echo "code_exports=$(classify_code_exports "$TMP_DIFF")"
    echo "editors=$(classify_editors "$TMP_DIFF")"
    echo "mermaid_corpus=$(classify_mermaid_corpus "$TMP_DIFF")"
  } >> "$out"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
