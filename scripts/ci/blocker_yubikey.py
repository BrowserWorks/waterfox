# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.

"""Manual recovery only. Run sign-blocker.py with yubikey-manager installed."""

import base64
import getpass
import json
import sys
import warnings
from contextlib import contextmanager

from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding
from ykman.device import list_all_devices
from ykman.piv import get_pivman_data, get_pivman_protected_data
from yubikit.core.smartcard import SW, ApduError, SmartCardConnection
from yubikit.piv import KEY_TYPE, PIN_POLICY, SLOT, TOUCH_POLICY, PivSession

# 9C belongs to MAR recovery. Never select a slot from a manifest or command line.
SLOT_ID = SLOT.RETIRED1


@contextmanager
def session():
    if not sys.stdin.isatty():
        raise ValueError("YubiKey operations require a local interactive terminal")
    devices = list_all_devices([SmartCardConnection])
    if len(devices) != 1:
        raise ValueError("Connect exactly one PIV-capable YubiKey")
    with devices[0][0].open_connection(SmartCardConnection) as connection:
        yield PivSession(connection)


def unlock(piv):
    with warnings.catch_warnings():
        warnings.simplefilter("error", getpass.GetPassWarning)
        piv.verify_pin(getpass.getpass("YubiKey PIV PIN: "))


def public_key(piv):
    metadata = piv.get_slot_metadata(SLOT_ID)
    if not (
        metadata.generated
        and metadata.key_type == KEY_TYPE.RSA4096
        and metadata.pin_policy == PIN_POLICY.ALWAYS
        and metadata.touch_policy == TOUCH_POLICY.ALWAYS
    ):
        raise ValueError(
            "Slot 82 requires an on-device RSA-4096 key with PIN and touch always"
        )
    return metadata.public_key


def ensure_empty(piv):
    for read, missing in (
        (piv.get_slot_metadata, SW.REFERENCE_DATA_NOT_FOUND),
        (piv.get_certificate, SW.FILE_NOT_FOUND),
    ):
        try:
            read(SLOT_ID)
        except ApduError as error:
            if error.sw != missing:
                raise
        else:
            raise ValueError("PIV slot 82 is occupied; refusing to replace it")


def generate_key():
    with session() as piv:
        ensure_empty(piv)
        if not get_pivman_data(piv).has_stored_key:
            raise ValueError("A PIN-protected management key is required")
        if (
            input("Generate a new blocker recovery key in empty slot 82? Type 82: ")
            != "82"
        ):
            raise ValueError("Enrollment cancelled")
        unlock(piv)
        management_key = get_pivman_protected_data(piv).key
        if not management_key:
            raise ValueError("Missing protected management key")
        piv.authenticate(management_key)
        ensure_empty(piv)
        print(
            "Generating an RSA-4096 key in slot 82. This can take several minutes. "
            "The light may flash rapidly. Leave the YubiKey connected and wait.",
            file=sys.stderr,
            flush=True,
        )
        key = piv.generate_key(
            SLOT_ID, KEY_TYPE.RSA4096, PIN_POLICY.ALWAYS, TOUCH_POLICY.ALWAYS
        )
        if public_key(piv) != key:
            raise ValueError("The slot does not match the newly generated key")
        return key


def enroll(path):
    original = path.read_bytes()
    pins = json.loads(original)
    if pins["yubikey"]:
        raise ValueError("A recovery key is already pinned")
    # Reserve a writable sibling before the irreversible hardware operation.
    temporary = path.with_suffix(".json.tmp")
    output = temporary.open("x", encoding="utf-8")
    try:
        with output:
            key = generate_key()
            der = key.public_bytes(
                serialization.Encoding.DER,
                serialization.PublicFormat.SubjectPublicKeyInfo,
            )
            pins["yubikey"] = base64.b64encode(der).decode("ascii")
            if pins["yubikey"] == pins["azure"]:
                raise ValueError("Recovery key must be independent of Azure")
            output.write(json.dumps(pins, indent=2) + "\n")
        if path.read_bytes() != original:
            raise ValueError(
                "Keyring changed during enrollment; recover the public key from slot 82"
            )
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)
    print(
        f"Enrolled the public key in {path}. Update the AUS pins and ship both pins before relying on recovery."
    )


def sign(payload, expected_key):
    with session() as piv:
        if public_key(piv) != expected_key:
            raise ValueError("PIV slot 82 does not match the pinned recovery key")
        unlock(piv)
        print("Touch the YubiKey to sign.", file=sys.stderr, flush=True)
        return piv.sign(
            SLOT_ID, KEY_TYPE.RSA4096, payload, hashes.SHA384(), padding.PKCS1v15()
        )
