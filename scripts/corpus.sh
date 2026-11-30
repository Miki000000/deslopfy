#!/usr/bin/env bash
# Lints the pinned corpus (corpus/projects.toml) and compares the findings with corpus/expected/.
#
#   scripts/corpus.sh               lint every project, compare; exit 0 same, 1 differs, 2 failed
#   scripts/corpus.sh --bless       lint every project, print the comparison, replace corpus/expected/
#   scripts/corpus.sh --shard I/N   lint only projects whose 0-based position mod N is I-1 (1-based I)
#   scripts/corpus.sh --compare     lint nothing; compare $CORPUS_OUT with corpus/expected/
#
# Environment:
#   DESLOPFY_BIN        the cargo-deslopfy binary; unset: cargo build --release --locked, then
#                       target/release/cargo-deslopfy (not needed by --compare)
#   CORPUS_DIR          checkouts, default target/corpus/checkouts
#   CORPUS_OUT          results of this run, default target/corpus/actual
#   CORPUS_TOOLCHAIN    rustup toolchain the binary runs with on the projects, default stable
#   CORPUS_DIFF_LIMIT   lines listed per direction in the report, default 200
#
# Files per project in the output directory: <name>.txt (default rules) and <name>.opt-in.txt (what
# the opt-in rules add), one `path:line [rule]` per line, sorted; logs/<name>.stderr is never compared.
# The comparison is Markdown on stdout, so CI can append it to the job summary.

set -euo pipefail
export LC_ALL=C

usage() {
  echo "usage: scripts/corpus.sh [--bless | --compare | --shard I/N]" >&2
  exit 2
}

die() {
  echo "corpus: $*" >&2
  exit 2
}

absolute() {
  case "$1" in
    /*) printf '%s\n' "$1" ;;
    *) printf '%s\n' "$PWD/$1" ;;
  esac
}

mode=run
shard_index=0
shard_count=1
case "$#" in
  0) ;;
  1)
    case "$1" in
      --bless) mode=bless ;;
      --compare) mode=compare ;;
      *) usage ;;
    esac
    ;;
  2)
    [[ "$1" == "--shard" ]] || usage
    [[ "$2" =~ ^([0-9]+)/([0-9]+)$ ]] || usage
    shard_count=$((10#${BASH_REMATCH[2]}))
    shard_index=$((10#${BASH_REMATCH[1]} - 1))
    if ((shard_index < 0 || shard_index >= shard_count)); then usage; fi
    mode=shard
    ;;
  *) usage ;;
esac

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
projects_file="$root/corpus/projects.toml"
expected="$root/corpus/expected"
checkouts="$(absolute "${CORPUS_DIR:-$root/target/corpus/checkouts}")"
out="$(absolute "${CORPUS_OUT:-$root/target/corpus/actual}")"
toolchain="${CORPUS_TOOLCHAIN:-stable}"
limit="${CORPUS_DIFF_LIMIT:-200}"
[[ "$limit" =~ ^[0-9]+$ ]] || die "CORPUS_DIFF_LIMIT must be a number, got '$limit'"

tmp="$(mktemp -d)"
current_dir=""
cleanup() {
  if [[ -n "$current_dir" ]]; then rm -f "$current_dir/deslopfy.toml"; fi
  rm -rf "$tmp"
}
trap cleanup EXIT

names=()
repos=()
revs=()

# shortcut: one project per line, read with sed; a project split over lines is rejected by the
# count check below. Upgrade to a real TOML reader if the list ever needs more fields.
load_projects() {
  local line lineno=0 name repo rev declared seen
  [[ -f "$projects_file" ]] || die "missing $projects_file"
  while IFS= read -r line; do
    lineno=$((lineno + 1))
    case "$line" in
      *"name ="*) ;;
      *) continue ;;
    esac
    name="$(printf '%s\n' "$line" | sed -n 's/.*name = "\([^"]*\)".*/\1/p')"
    repo="$(printf '%s\n' "$line" | sed -n 's/.*repo = "\([^"]*\)".*/\1/p')"
    rev="$(printf '%s\n' "$line" | sed -n 's/.*rev = "\([^"]*\)".*/\1/p')"
    [[ -n "$name" && -n "$repo" && -n "$rev" ]] ||
      die "projects.toml line $lineno: expected name, repo and rev on one line"
    [[ "$name" =~ ^[A-Za-z0-9._-]+$ ]] || die "projects.toml line $lineno: bad name '$name'"
    [[ "$rev" =~ ^[0-9a-f]{40}$ ]] || die "projects.toml line $lineno: rev of $name is not 40 hex digits"
    for seen in "${names[@]+"${names[@]}"}"; do
      [[ "$seen" != "$name" ]] || die "projects.toml line $lineno: duplicate name '$name'"
    done
    names+=("$name")
    repos+=("$repo")
    revs+=("$rev")
  done <"$projects_file"
  declared="$(grep -c 'name =' "$projects_file" || true)"
  ((${#names[@]} > 0)) || die "projects.toml lists no project"
  ((${#names[@]} == declared)) ||
    die "projects.toml: parsed ${#names[@]} project(s) but $declared line(s) contain 'name ='"
}

bin=""
opt_in_rules=()

prepare_binary() {
  if [[ -n "${DESLOPFY_BIN:-}" ]]; then
    bin="$(absolute "$DESLOPFY_BIN")"
  else
    (cd "$root" && cargo build --release --locked --bin cargo-deslopfy) || die "cargo build failed"
    bin="$root/target/release/cargo-deslopfy"
  fi
  [[ -x "$bin" ]] || die "binary '$bin' is not executable"
  local listing rule
  listing="$(cd "$root" && RUSTUP_TOOLCHAIN="$toolchain" "$bin" deslopfy rules)" ||
    die "'$bin deslopfy rules' failed"
  while IFS= read -r rule; do
    opt_in_rules+=("$rule")
  done < <(printf '%s\n' "$listing" | awk '$0 !~ /^[[:space:]]/ && $2 == "opt-in" { print $1 }')
  ((${#opt_in_rules[@]} > 0)) || die "'deslopfy rules' lists no opt-in rule"
}

fetch_project() {
  local repo="$1" rev="$2" dir="$3" head=""
  if [[ -d "$dir/.git" ]]; then
    head="$(git -C "$dir" rev-parse HEAD 2>/dev/null)" || head=""
    if [[ "$head" == "$rev" ]]; then return 0; fi
  fi
  rm -rf "$dir"
  mkdir -p "$dir" || return 1
  git -C "$dir" init -q || return 1
  git -C "$dir" fetch -q --depth 1 "https://github.com/$repo" "$rev" || return 1
  git -C "$dir" -c advice.detachedHead=false checkout -q FETCH_HEAD || return 1
}

# Runs the binary in a checkout; leaves the JSON in $2. The exit codes 0 and 1 are both a result.
run_json() {
  local dir="$1" json="$2" errlog="$3" status=0
  (cd "$dir" && RUSTUP_TOOLCHAIN="$toolchain" "$bin" deslopfy --format json >"$json" 2>>"$errlog") ||
    status=$?
  if ((status > 1)); then
    echo "exit code $status"
    return 1
  fi
  if ! jq -e '(.files | type == "number") and .files > 0 and (.findings | type == "array")' \
    "$json" >/dev/null 2>&1; then
    echo "no valid JSON document with files > 0"
    return 1
  fi
}

json_to_list() {
  jq -r '.findings[] | "\(.path):\(.line) [\(.rule)]"' "$1" | sort
}

write_config() {
  local rule
  {
    echo "[rules]"
    for rule in "${opt_in_rules[@]}"; do
      printf '%s = "on"\n' "$rule"
    done
  } >"$1/deslopfy.toml"
}

fail_project() {
  local name="$1" what="$2" errlog="$3"
  printf 'corpus: %s: %s\n' "$name" "$what" >&2
  if [[ -s "$errlog" ]]; then cat "$errlog" >&2; fi
}

# Every failure path returns 1 explicitly: the caller tests the result, which switches `set -e` off.
lint_project() {
  local name="$1" repo="$2" rev="$3"
  local dir="$checkouts/$name" errlog="$out/logs/$name.stderr"
  local default_json="$tmp/$name.default.json" all_json="$tmp/$name.all.json"
  local default_list="$tmp/$name.default.list" all_list="$tmp/$name.all.list" what
  : >"$errlog"
  rm -f "$out/$name.txt" "$out/$name.opt-in.txt"

  if ! fetch_project "$repo" "$rev" "$dir" 2>>"$errlog"; then
    fail_project "$name" "fetching $repo at $rev failed" "$errlog"
    return 1
  fi

  current_dir="$dir"
  rm -f "$dir/deslopfy.toml"
  if ! what="$(run_json "$dir" "$default_json" "$errlog")"; then
    fail_project "$name" "default run: $what" "$errlog"
    return 1
  fi
  write_config "$dir"
  if ! what="$(run_json "$dir" "$all_json" "$errlog")"; then
    fail_project "$name" "all-rules run: $what" "$errlog"
    return 1
  fi
  rm -f "$dir/deslopfy.toml"
  current_dir=""

  json_to_list "$default_json" >"$default_list"
  json_to_list "$all_json" >"$all_list"
  if [[ -n "$(comm -23 "$default_list" "$all_list")" ]]; then
    fail_project "$name" "the default run has findings the all-rules run lacks" "$errlog"
    return 1
  fi
  cp "$default_list" "$out/$name.txt"
  comm -13 "$default_list" "$all_list" >"$out/$name.opt-in.txt"
}

lint_all() {
  local index failed=0 linted=0
  rm -rf "$out/logs"
  rm -f "$out"/*.txt
  mkdir -p "$out/logs" "$checkouts"
  for index in "${!names[@]}"; do
    if ((index % shard_count != shard_index)); then continue; fi
    linted=$((linted + 1))
    if ! lint_project "${names[$index]}" "${repos[$index]}" "${revs[$index]}"; then
      failed=$((failed + 1))
    fi
  done
  echo "corpus: linted $linted project(s), $failed failed" >&2
  if ((failed > 0)); then exit 2; fi
}

# Prints "<name><TAB><line>" for both files of every project in directory $1.
tag_dir() {
  local dir="$1" name file
  for name in "${names[@]}"; do
    for file in "$dir/$name.txt" "$dir/$name.opt-in.txt"; do
      if [[ -f "$file" ]]; then awk -v project="$name" '{ print project "\t" $0 }' "$file"; fi
    done
  done | sort
}

rules_stream() {
  awk -F'\t' -v tag="$1" '{ rule = $2; sub(/^.*\[/, "", rule); sub(/\]$/, "", rule); print tag "\t" rule }' "$2"
}

projects_stream() {
  awk -F'\t' -v tag="$1" '{ print tag "\t" $1 }' "$2"
}

# Reads "B<TAB>key", "A<TAB>key" and "Z<TAB>key" lines (before, after, key with no count).
count_table() {
  printf '| %s | before | after | diff |\n|---|---:|---:|---:|\n' "$1"
  awk -F'\t' '
    $1 == "B" { before[$2]++; keys[$2] = 1 }
    $1 == "A" { after[$2]++; keys[$2] = 1 }
    $1 == "Z" { keys[$2] = 1 }
    END {
      for (key in keys) {
        printf("| %s | %d | %d | %+d |\n", key, before[key], after[key], after[key] - before[key]) | "sort"
        total_before += before[key]
        total_after += after[key]
      }
      close("sort")
      printf("| **total** | %d | %d | %+d |\n", total_before, total_after, total_after - total_before)
    }'
}

# Prints the first $limit lines of the findings in $2 as `<sign> [rule] <link>`.
list_findings() {
  local sign="$1" file="$2" formatted="$tmp/formatted.$1"
  awk -F'\t' -v sign="$sign" '
    FNR == NR { repo[$1] = $2; rev[$1] = $3; next }
    {
      rest = $2
      if (!match(rest, / \[[^ ]*\]$/)) { print sign " " $1 " " rest; next }
      rule = substr(rest, RSTART + 2, RLENGTH - 3)
      place = substr(rest, 1, RSTART - 1)
      if (!match(place, /:[0-9]+$/)) { print sign " [" rule "] " $1 " " place; next }
      printf("%s [%s] https://github.com/%s/blob/%s/%s#L%s\n", sign, rule, repo[$1], rev[$1],
        substr(place, 1, RSTART - 1), substr(place, RSTART + 1))
    }' "$tmp/projects.tsv" "$file" >"$formatted"
  head -n "$limit" "$formatted"
}

count_lines() {
  awk 'END { print NR }' "$1"
}

changed=0

compare_all() {
  local index name run=0 missing="" stale="" file base listed_name
  local before="$tmp/before.all" after="$tmp/after.all"
  local added_count gone_count expected_file

  for name in "${names[@]}"; do
    if [[ -f "$out/$name.txt" && -f "$out/$name.opt-in.txt" ]]; then
      run=$((run + 1))
    else
      missing="$missing $name"
    fi
  done
  echo "corpus: $run project(s) run, ${#names[@]} listed" >&2
  [[ -z "$missing" ]] || die "no result in $out for:$missing"

  if [[ -d "$expected" && "$mode" != "bless" ]]; then
    for file in "$expected"/*; do
      [[ -e "$file" ]] || continue
      base="$(basename "$file")"
      listed_name="${base%.opt-in.txt}"
      if [[ "$listed_name" == "$base" ]]; then listed_name="${base%.txt}"; fi
      for name in "${names[@]}"; do
        if [[ "$name" == "$listed_name" && "$base" == "$listed_name".* ]]; then
          listed_name=""
          break
        fi
      done
      if [[ -n "$listed_name" ]]; then stale="$stale $base"; fi
    done
    [[ -z "$stale" ]] || die "corpus/expected/ holds files of no listed project:$stale"
  fi

  tag_dir "$expected" >"$before"
  tag_dir "$out" >"$after"
  for index in "${!names[@]}"; do
    printf '%s\t%s\t%s\n' "${names[$index]}" "${repos[$index]}" "${revs[$index]}"
  done >"$tmp/projects.tsv"
  comm -13 "$before" "$after" >"$tmp/added.raw"
  comm -23 "$before" "$after" >"$tmp/gone.raw"
  added_count="$(count_lines "$tmp/added.raw")"
  gone_count="$(count_lines "$tmp/gone.raw")"

  changed=0
  if ((added_count > 0 || gone_count > 0)); then changed=1; fi
  for name in "${names[@]}"; do
    for file in "$name.txt" "$name.opt-in.txt"; do
      expected_file="$expected/$file"
      if [[ ! -f "$expected_file" ]]; then expected_file=/dev/null; fi
      if ! cmp -s "$expected_file" "$out/$file"; then changed=1; fi
    done
  done

  if ((changed)); then
    echo "## Corpus: findings changed (+$added_count, -$gone_count)"
  else
    echo "## Corpus: no change"
  fi
  echo
  echo "${#names[@]} projects listed, $run linted."
  echo
  {
    rules_stream B "$before"
    rules_stream A "$after"
  } | count_table rule
  echo
  {
    projects_stream B "$before"
    projects_stream A "$after"
    for name in "${names[@]}"; do printf 'Z\t%s\n' "$name"; done
  } | count_table project
  echo
  echo "### New findings ($added_count)"
  echo
  echo '```diff'
  list_findings "+" "$tmp/added.raw"
  echo '```'
  echo
  echo "### Gone findings ($gone_count)"
  echo
  echo '```diff'
  list_findings "-" "$tmp/gone.raw"
  echo '```'
  if ((added_count > limit || gone_count > limit)); then
    echo
    echo "Lists are capped at CORPUS_DIFF_LIMIT=$limit lines each."
  fi
}

bless_all() {
  local name
  mkdir -p "$expected"
  rm -f "$expected"/*.txt
  for name in "${names[@]}"; do
    cp "$out/$name.txt" "$out/$name.opt-in.txt" "$expected/"
  done
  echo "corpus: blessed ${#names[@]} project(s) into corpus/expected/" >&2
}

load_projects
case "$mode" in
  compare) compare_all ;;
  shard)
    prepare_binary
    lint_all
    ;;
  run | bless)
    prepare_binary
    lint_all
    compare_all
    if [[ "$mode" == "bless" ]]; then
      bless_all
      exit 0
    fi
    ;;
  *) usage ;;
esac
if ((changed)); then exit 1; fi
