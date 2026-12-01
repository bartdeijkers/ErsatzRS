"""Submit one Box-style viewer code using only the jukebox v1 protocol."""

import argparse
import http.client
import json
import os
from pathlib import Path
from urllib.parse import urlsplit


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("origin", help="management origin, for example https://box.example")
    parser.add_argument("channel", type=int)
    parser.add_argument("codes", type=Path, help='adapter-owned JSON map, e.g. {"001": 123}')
    parser.add_argument("code", help="three digits shown in the channel ticker")
    parser.add_argument("requester", help="opaque viewer identity within this adapter")
    parser.add_argument("command", help="reuse this idempotency key for all retries of this command")
    args = parser.parse_args()
    if len(args.code) != 3 or not args.code.isascii() or not args.code.isdecimal() or args.code == "000":
        parser.error("enter a request code from 001 to 999")
    codes = json.loads(args.codes.read_text(encoding="utf-8"))
    video = codes.get(args.code)
    if type(video) is not int or video <= 0:
        parser.error("unknown request code")
    origin = urlsplit(args.origin)
    if (not origin.hostname or origin.username is not None or origin.password is not None
            or origin.path not in ("", "/") or origin.query or origin.fragment):
        parser.error("expected a management origin")
    if origin.scheme == "https":
        connection = http.client.HTTPSConnection(origin.hostname, origin.port, timeout=15)
    elif origin.scheme == "http" and origin.hostname in ("localhost", "127.0.0.1", "::1"):
        connection = http.client.HTTPConnection(origin.hostname, origin.port, timeout=15)
    else:
        parser.error("use HTTPS or a loopback HTTP address")
    token = os.environ.get("ERSATZRS_JUKEBOX_BEARER")
    if not token:
        parser.error("configure ERSATZRS_JUKEBOX_BEARER for this adapter")
    try:
        connection.request("POST", f"/jukebox/v1/channels/{args.channel}/requests",
                           body=json.dumps({"media_item_id": video, "requester_id": args.requester,
                                            "idempotency_key": args.command}),
                           headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"})
        response = connection.getresponse()
        if response.status != 200:
            parser.exit(1, f"Submission returned HTTP {response.status}\n")
        receipt = json.load(response)
        outcome = receipt["state"]
        if receipt.get("reason"):
            outcome += f' ({receipt["reason"]})'
        print(f'{args.code}: {outcome}, request {receipt["id"]}')
    finally:
        connection.close()


if __name__ == "__main__":
    main()
