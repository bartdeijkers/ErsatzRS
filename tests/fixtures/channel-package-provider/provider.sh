#!/bin/sh
# Unix test provider. Only the test host supplies the optional local playback clips.
set -eu

entry() {
    printf '{"id":"listing-%s","provider_id":"source-%s","url":"https://media.example.org/watch/%s","title":"Station %s","year":2024,"duration_seconds":30,"liveness":"finite"}\n' "$1" "$1" "$1" "$1"
}

case "$1" in
    list)
        case "$ERSATZRS_REMOTE_STREAM_PLAYLIST_URL" in
            https://media.example.org/1) entry 1 ;;
            https://media.example.org/2) entry 2 ;;
            https://media.example.org/rotated) entry 1 | sed 's@watch/1@watch/revised@' ;;
            https://media.example.org/unavailable)
                printf '{"id":"listing-unavailable","provider_id":"source-unavailable","url":"https://media.example.org/watch/unavailable","title":"Unavailable bulletin","availability":"unavailable","duration_seconds":30,"liveness":"finite"}\n' ;;
            https://media.example.org/multiple) entry 1; entry 2 ;;
            *) exit 2 ;;
        esac ;;
    item)
        test "$ERSATZRS_ADDON_CAPABILITY" = remote-stream.item.v2
        case "$ERSATZRS_REMOTE_STREAM_ITEM_IDS" in
            source-1|source-2)
                printf '{"provider_id":"%s","plot":"Details %s","year":1990}\n' "$ERSATZRS_REMOTE_STREAM_ITEM_IDS" "${ERSATZRS_REMOTE_STREAM_ITEM_IDS#source-}" ;;
            *) exit 2 ;;
        esac ;;
    play)
        case "$ERSATZRS_REMOTE_STREAM_URL" in
            https://media.example.org/watch/1|https://media.example.org/watch/revised) exec cat 1.ts ;;
            https://media.example.org/watch/2) exec cat 2.ts ;;
            *) exit 2 ;;
        esac ;;
    *) exit 2 ;;
esac
