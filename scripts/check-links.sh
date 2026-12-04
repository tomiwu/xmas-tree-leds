#!/usr/bin/env bash
# Check the relative links in the Markdown files (issue 22).
# Usage: scripts/check-links.sh [root]
# The default root is the repository. The script reads each *.md file that git
# tracks or that is new and not ignored
# (all *.md files when the root is not a git repository).
# It fails when a link target does not exist or when a link path starts with "/".
# It skips web links (http, https, mailto), pure anchors and code fences.
set -euo pipefail

ROOT="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
cd "$ROOT"

list_files() {
    if git rev-parse --is-inside-work-tree >/dev/null 2>&1 && [ "$(git rev-parse --show-toplevel)" = "$PWD" ]; then
        git ls-files --cached --others --exclude-standard '*.md'
    else
        find . -name '*.md' -not -path './target/*' | sed 's|^\./||'
    fi
}

# Print the link targets of one file, one for each line. Code fences are skipped.
link_targets() {
    awk '/^```/ { fence = !fence; next } !fence' "$1" |
        grep -oE '\]\([^)]*\)' |
        sed -e 's/^](//' -e 's/)$//' -e 's/[[:space:]].*$//' || true
}

# Return 0 when the target is a link that this script checks.
is_checked() {
    case "$1" in
        '' | '#'* | http://* | https://* | mailto:*) return 1 ;;
        *) return 0 ;;
    esac
}

# Print an error and return 1 when the target of a link is bad.
check_target() {
    local file="$1" target="$2" path
    path="${target%%#*}"
    if [ -z "$path" ]; then
        return 0
    fi
    case "$path" in
        /*)
            echo "error: $file: absolute link '$target'" >&2
            return 1
            ;;
    esac
    if [ ! -e "$(dirname "$file")/$path" ]; then
        echo "error: $file: broken link '$target'" >&2
        return 1
    fi
}

errors=0
count=0
while IFS= read -r file; do
    while IFS= read -r target; do
        if is_checked "$target"; then
            count=$((count + 1))
            check_target "$file" "$target" || errors=$((errors + 1))
        fi
    done < <(link_targets "$file")
done < <(list_files)

echo "checked $count relative links, $errors errors"
[ "$errors" -eq 0 ]
