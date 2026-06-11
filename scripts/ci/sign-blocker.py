#!/usr/bin/env python3
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.
# /// script
# dependencies = ["cryptography==49.0.0"]
# ///

"""Verify Waterfox blocker v3 manifests offline or sign a YubiKey recovery snapshot."""

import argparse
import base64
import json
import os
import re
import sys
import time
from pathlib import Path

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding, rsa

PINS = (
    Path(__file__).resolve().parents[2]
    / "waterfox/browser/components/blocker/manifest-keys.json"
)
MAX_BYTES = 4 * 1024 * 1024
TEXT_TYPES = {
    "application/javascript",
    "application/json",
    "text/css",
    "text/html",
    "text/javascript",
    "text/plain",
    "text/xml",
}
BINARY_TYPES = {"audio/mp3", "image/gif", "image/png", "video/mp4"}


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), allow_nan=False)


def read_json(path):
    with path.open("rb") as stream:
        data = stream.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES:
        raise ValueError("File exceeds 4 MiB")
    return json.loads(data.decode("utf-8"))


def decode_base64(value):
    decoded = base64.b64decode(value, validate=True)
    if base64.b64encode(decoded).decode("ascii") != value:
        raise ValueError("Noncanonical base64")
    return decoded


def load_keys():
    pins = read_json(PINS)
    if (
        not isinstance(pins, dict)
        or set(pins) != {"azure", "yubikey"}
        or not all(isinstance(pin, str) for pin in pins.values())
    ):
        raise ValueError("Invalid blocker keyring")
    if not pins["azure"] or pins["azure"] == pins["yubikey"]:
        raise ValueError("Expected a primary key and an independent recovery key")
    keys = {}
    for name in ("azure", "yubikey"):
        pin = pins[name]
        if pin == "":
            continue
        der = decode_base64(pin)
        key = serialization.load_der_public_key(der)
        if (
            not isinstance(key, rsa.RSAPublicKey)
            or key.key_size != 4096
            or key.public_bytes(
                serialization.Encoding.DER,
                serialization.PublicFormat.SubjectPublicKeyInfo,
            )
            != der
        ):
            raise ValueError(f"Expected an RSA-4096 SPKI for {name}")
        keys[name] = key
    return keys


def validate_dependencies(scriptlets):
    by_name = {entry["name"]: entry for entry in scriptlets}
    visiting = set()
    depths = {}

    def visit(name):
        if name in visiting or len(visiting) + depths.get(name, 1) > 64:
            raise ValueError("Cyclic or excessively deep scriptlet dependency")
        if name in depths:
            return depths[name]
        visiting.add(name)
        entry = by_name[name]
        depth = 1
        for dep in entry["dependencies"]:
            if dep not in by_name or by_name[dep]["permission"] > entry["permission"]:
                raise ValueError("Missing or restricted scriptlet dependency")
            depth = max(depth, 1 + visit(dep))
        visiting.remove(name)
        depths[name] = depth
        return depth

    for name in by_name:
        visit(name)


def validate_inputs(inputs):
    if not isinstance(inputs, dict) or set(inputs) != {
        "ublock",
        "brave",
        "scriptlets",
        "resources",
    }:
        raise ValueError(
            "Expected a blocker manifest input from update-bundled-assets.js"
        )
    for source in ("ublock", "brave"):
        if not isinstance(inputs[source], str) or not re.fullmatch(
            r"[0-9a-f]{40}", inputs[source]
        ):
            raise ValueError(f"Invalid {source} revision")
    identifiers = set()
    for field in ("scriptlets", "resources"):
        entries = inputs[field]
        if not isinstance(entries, list) or not entries:
            raise ValueError(f"Missing {field}")
        for entry in entries:
            native = field == "scriptlets"
            name = entry["name"]
            aliases = entry["aliases"] if native else entry.get("aliases", [])
            deps = entry["dependencies"] if native else entry.get("dependencies", [])
            permission = entry["permission"] if native else entry.get("permission", 0)
            mime = entry["kind"]["mime"]
            if (
                not isinstance(aliases, list)
                or not isinstance(deps, list)
                or (deps and not native)
                or type(permission) is not int
                or permission not in (0, 1)
                or (mime not in TEXT_TYPES and mime not in BINARY_TYPES)
            ):
                raise ValueError("Invalid resource metadata")
            for identifier in (name, *aliases):
                if (
                    not isinstance(identifier, str)
                    or not re.fullmatch(r"\S+", identifier)
                    or identifier in identifiers
                ):
                    raise ValueError("Invalid or duplicate resource identifier")
                identifiers.add(identifier)
            content = decode_base64(entry["content"])
            if not content and name != "empty":
                raise ValueError(f"Empty resource: {name}")
            source = content.decode("utf-8") if mime in TEXT_TYPES else None
            if not native:
                continue
            restricted = any(
                identifier.startswith("trusted-")
                or identifier in {"proxy-apply-config.js", "prevent-clipboard-write.js"}
                for identifier in (name, *aliases)
            )
            if (
                mime != "application/javascript"
                or (restricted and permission != 1)
                or not name.endswith((".fn", ".js"))
                or (name.endswith(".fn") and aliases)
                or any(not alias.endswith(".js") for alias in aliases)
                or (
                    name.endswith(".js")
                    and not re.match(r"function\s+[^(){}\s]+\s*\(", source)
                )
            ):
                raise ValueError(f"Invalid scriptlet: {name}")
    if not any(entry["name"].endswith(".js") for entry in inputs["scriptlets"]):
        raise ValueError("No callable scriptlets")
    validate_dependencies(inputs["scriptlets"])


def verify_signature(key, payload, signature):
    key.verify(signature, payload, padding.PKCS1v15(), hashes.SHA384())


def verify_manifest(envelope, keys):
    if not isinstance(envelope, dict) or set(envelope) != {"payload", "signature"}:
        raise ValueError("Invalid blocker envelope")
    payload = envelope["payload"].encode("utf-8")
    signature = decode_base64(envelope["signature"])
    for name, key in keys.items():
        try:
            verify_signature(key, payload, signature)
        except InvalidSignature:
            continue
        inputs = json.loads(payload)
        issued_at = inputs.pop("issuedAt")
        if (
            type(issued_at) is not int
            or inputs.pop("version") != 3
            or not -300_000
            <= time.time_ns() // 1_000_000 - issued_at
            <= 30 * 86_400_000
        ):
            raise ValueError("Invalid or expired blocker manifest")
        validate_inputs(inputs)
        return name
    raise InvalidSignature("No trusted signature")


def sign_manifest(inputs, keys):
    validate_inputs(inputs)
    if "yubikey" not in keys:
        raise ValueError("No yubikey key enrolled")
    snapshot = {"version": 3, "issuedAt": time.time_ns() // 1_000_000, **inputs}
    text = compact(snapshot)
    payload = text.encode("utf-8")
    # Account for JSON escapes and the fixed-width RSA-4096 signature before signing.
    envelope = {"payload": text, "signature": base64.b64encode(bytes(512)).decode()}
    if len(compact(envelope).encode("utf-8")) > MAX_BYTES:
        raise ValueError("Signed envelope exceeds 4 MiB")
    from blocker_yubikey import sign

    key = keys["yubikey"]
    signature = sign(payload, key)
    verify_signature(key, payload, signature)
    envelope["signature"] = base64.b64encode(signature).decode()
    return envelope


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    operation = parser.add_mutually_exclusive_group(required=True)
    operation.add_argument("--input", type=Path, help="Validated generator output")
    operation.add_argument(
        "--verify", type=Path, help="Verify a signed envelope offline"
    )
    operation.add_argument(
        "--enroll-yubikey",
        action="store_true",
        help="Create a recovery key in empty PIV slot 82",
    )
    operation.add_argument(
        "--check-yubikey",
        action="store_true",
        help="Sign and verify a local challenge without creating a manifest",
    )
    parser.add_argument("--signer", choices=["yubikey"], help="Explicit recovery only")
    parser.add_argument("--output", type=Path, help="New file for the signed envelope")
    args = parser.parse_args()
    if bool(args.input) != bool(args.output) or bool(args.input) != bool(args.signer):
        parser.error("Use --signer yubikey, --input and --output together")
    try:
        keys = load_keys()
        if args.enroll_yubikey:
            from blocker_yubikey import enroll

            enroll(PINS)
        elif args.check_yubikey:
            if "yubikey" not in keys:
                raise ValueError("No yubikey key enrolled")
            from blocker_yubikey import sign

            key = keys["yubikey"]
            challenge = b"Waterfox blocker recovery check\0" + os.urandom(32)
            verify_signature(key, challenge, sign(challenge, key))
            print("Verified a local signature with the pinned YubiKey recovery key.")
        elif args.verify:
            print("Verified with", verify_manifest(read_json(args.verify), keys))
        else:
            if args.output.exists():
                raise ValueError("Output already exists")
            envelope = sign_manifest(read_json(args.input), keys)
            with args.output.open("x", encoding="utf-8") as output:
                output.write(compact(envelope))
            print(f"Signed and verified {args.output} with {args.signer}")
    except (
        OSError,
        ValueError,
        KeyError,
        TypeError,
        AttributeError,
        InvalidSignature,
        ImportError,
    ) as error:
        print(
            f"Blocker signing failed: {error or 'signature verification failed'}",
            file=sys.stderr,
        )
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
