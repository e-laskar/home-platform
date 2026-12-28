#!/usr/bin/env bash
# Publishes the image of this commit, then makes `latest` the newest commit of main that has one.
# Runs of merges close together finish in any order: an older one must not take `latest` back.
set -euo pipefail

docker buildx imagetools create -t "$IMAGE:$GITHUB_SHA" \
  "$IMAGE:$GITHUB_SHA-amd64" "$IMAGE:$GITHUB_SHA-arm64"

git fetch --quiet origin main
for commit in $(git rev-list origin/main); do
  if told=$(docker buildx imagetools inspect "$IMAGE:$commit" 2>&1); then
    docker buildx imagetools create -t "$IMAGE:latest" "$IMAGE:$commit"
    echo "latest is $commit"
    exit 0
  fi
  # Any other failure could hide a newer image, so it stops here.
  if ! grep -qi 'not found' <<< "$told"; then
    echo "$told" >&2
    exit 1
  fi
done
echo "No commit of main has an image" >&2
exit 1
