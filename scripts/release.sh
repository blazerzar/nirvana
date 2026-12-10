#!/usr/bin/env bash
#MISE description="Open a PR that bumps the version and updates CHANGELOG.md, CI tags and releases it after the merge"
#USAGE arg "[version]" help="Version to release, e.g. 0.4.0 (default: computed from the commits since the last release)"
set -euo pipefail

fail() {
    echo "$1" >&2
    exit 1
}

[[ $(git branch --show-current) == main ]] || fail "Run the release from main."
[[ -z $(git status --porcelain) ]] || fail "The working tree is not clean."
git fetch --quiet --tags origin main
[[ $(git rev-parse HEAD) == $(git rev-parse origin/main) ]] || fail "main is not up to date with origin/main."

last=$(git describe --tags --abbrev=0 --match 'v*')
[[ -n $(git log --oneline "$last..HEAD") ]] || fail "No commits since $last."

version=${usage_version:-$(git cliff --bumped-version)}
version=${version#v}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || fail "$version is not a valid version."
! git rev-parse -q --verify "refs/tags/v$version" >/dev/null || fail "v$version is already released."

notes=$(mktemp)
trap 'rm -f "$notes"' EXIT
git cliff --unreleased --tag "v$version" --strip header >"$notes"
echo "Releasing v$version (last release $last):"
cat "$notes"

branch=release/v$version
git switch --quiet --detach
trap 'rm -f "$notes"; git switch --quiet --force main' EXIT
sed -i.bak "s/^version = \".*\"/version = \"$version\"/" Cargo.toml
rm Cargo.toml.bak
cargo update --workspace --quiet
git cliff --unreleased --tag "v$version" --prepend CHANGELOG.md
git commit --quiet --all --message "chore(release): v$version"
git push --quiet origin "HEAD:refs/heads/$branch"

gh pr create --base main --head "$branch" --title "chore(release): v$version" --body-file "$notes"
echo "Add a summary to CHANGELOG.md on $branch if needed, then merge the PR."
