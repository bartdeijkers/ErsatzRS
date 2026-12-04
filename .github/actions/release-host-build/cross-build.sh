#!/usr/bin/env bash
set -euo pipefail

# The Docker daemon can outlive both cross and its Actions runner. Each runner
# runs one job at a time; two runners on the same daemon have separate owners.
owner=$(printf '%s\0' "${GITHUB_REPOSITORY_ID:?}" "${RUNNER_NAME:?}" "${RUNNER_TEMP:?}" | sha256sum)
label="org.ersatzrs.release-cross-runner=${owner%% *}"
export CROSS_CONTAINER_OPTS="${CROSS_CONTAINER_OPTS:+$CROSS_CONTAINER_OPTS }--label=$label --label=org.ersatzrs.release-run=${GITHUB_RUN_ID:?}"

stop_compilers() {
    local ids
    ids=$(docker ps --quiet --filter "label=$label") || return 1
    if [[ -n "$ids" ]]; then
        local containers
        mapfile -t containers <<< "$ids"
        docker stop --timeout 2 "${containers[@]}"
    fi
}

interrupt() {
    if [[ -n "${child:-}" ]]; then
        kill -TERM "$child" 2>/dev/null || true
    fi
    exit "$1"
}

# Recover an interrupted runner before accepting new work for this owner.
stop_compilers
trap stop_compilers EXIT
trap 'interrupt 130' INT
trap 'interrupt 143' TERM
cross build --release --bin ersatzrs-web --bin ersatzrs-scanner \
    --bin ersatzrs-healthcheck --target "$1" &
child=$!
# An explicit wait lets Bash handle cancellation while the compiler is active.
wait "$child"
