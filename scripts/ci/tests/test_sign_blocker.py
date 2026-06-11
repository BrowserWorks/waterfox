# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at http://mozilla.org/MPL/2.0/.

import base64
import importlib.util
import json
import sys
import tempfile
import unittest
from contextlib import nullcontext
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding, rsa

SPEC = importlib.util.spec_from_file_location(
    "sign_blocker", Path(__file__).resolve().parents[1] / "sign-blocker.py"
)
signer = importlib.util.module_from_spec(SPEC)
with patch.object(sys, "path", [str(Path(SPEC.origin).parent), *sys.path]):
    SPEC.loader.exec_module(signer)
    if importlib.util.find_spec("ykman"):
        import blocker_yubikey as piv
    else:
        piv = None


def pin(key):
    der = key.public_bytes(
        serialization.Encoding.DER, serialization.PublicFormat.SubjectPublicKeyInfo
    )
    return base64.b64encode(der).decode()


def candidate():
    return {
        "ublock": "a" * 40,
        "brave": "b" * 40,
        "scriptlets": [
            {
                "name": "demo.js",
                "kind": {"mime": "application/javascript"},
                "content": base64.b64encode(b"function demo() {}").decode(),
                "aliases": ["café.js"],
                "dependencies": [],
                "permission": 0,
            }
        ],
        "resources": [{"name": "empty", "kind": {"mime": "text/plain"}, "content": ""}],
    }


class SigningFixture(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.primary = rsa.generate_private_key(public_exponent=65537, key_size=4096)
        cls.recovery = rsa.generate_private_key(public_exponent=65537, key_size=4096)
        cls.keys = {
            "azure": cls.primary.public_key(),
            "yubikey": cls.recovery.public_key(),
        }

    def setUp(self):
        directory = self.enterContext(tempfile.TemporaryDirectory())
        self.path = Path(directory) / "manifest-keys.json"
        self.pins = {"azure": pin(self.keys["azure"]), "yubikey": ""}
        self.path.write_text(json.dumps(self.pins))
        self.enterContext(patch.object(signer, "PINS", self.path))


class BlockerSigningTests(SigningFixture):
    def setUp(self):
        super().setUp()
        self.sign = Mock(side_effect=self.sign_recovery)
        self.enterContext(
            patch.dict(
                sys.modules, {"blocker_yubikey": SimpleNamespace(sign=self.sign)}
            )
        )

    def sign_recovery(self, payload, expected):
        self.assertEqual(expected, self.keys["yubikey"])
        return self.recovery.sign(payload, padding.PKCS1v15(), hashes.SHA384())

    def test_exact_payload_and_offline_verification(self):
        data = candidate()
        envelope = signer.sign_manifest(data, self.keys)
        payload = envelope["payload"]
        self.assertIn("café.js", payload)
        self.assertEqual(
            payload,
            signer.compact({
                "version": 3,
                "issuedAt": json.loads(payload)["issuedAt"],
                **data,
            }),
        )
        self.sign.assert_called_once_with(payload.encode(), self.keys["yubikey"])
        self.assertEqual(signer.verify_manifest(envelope, self.keys), "yubikey")
        signature = self.primary.sign(
            payload.encode(), padding.PKCS1v15(), hashes.SHA384()
        )
        envelope["signature"] = base64.b64encode(signature).decode()
        self.assertEqual(signer.verify_manifest(envelope, signer.load_keys()), "azure")
        with self.assertRaises(InvalidSignature):
            signer.verify_manifest({**envelope, "payload": payload + " "}, self.keys)
        with self.assertRaises(InvalidSignature):
            signer.verify_manifest(envelope, {"azure": self.keys["yubikey"]})
        with self.assertRaises(ValueError):
            signer.verify_manifest({**envelope, "extra": 1}, self.keys)

    def test_expired_and_future_manifests(self):
        now = signer.time.time_ns()
        for offset in (-31 * 86400, 3600):
            with patch.object(
                signer.time, "time_ns", return_value=now + offset * 10**9
            ):
                envelope = signer.sign_manifest(candidate(), self.keys)
            with self.assertRaisesRegex(ValueError, "expired"):
                signer.verify_manifest(envelope, self.keys)

    def test_reject_bad_inputs_before_signing(self):
        data = candidate()
        entry = data["scriptlets"][0]
        for invalid in [
            {"issuedAt": 1},
            {"ublock": "latest"},
            {"resources": []},
            {
                "resources": [
                    {**data["resources"][0], "name": "demo.js", "content": "YQ=="}
                ]
            },
            *(
                {"scriptlets": [{**entry, **change}]}
                for change in [
                    {"aliases": "abc"},
                    {"aliases": ["trusted-name.js"]},
                    {"permission": True},
                    {"dependencies": ["absent.fn"]},
                    {"dependencies": ["demo.js"]},
                    {"content": "YQ=="},
                    {"content": "!bad"},
                    {"kind": {"mime": "image/png"}},
                ]
            ),
        ]:
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                signer.sign_manifest({**data, **invalid}, self.keys)
        with patch.object(
            signer, "MAX_BYTES", len(signer.compact(data).encode()) + 512
        ), self.assertRaisesRegex(ValueError, "envelope"):
            signer.sign_manifest(data, self.keys)
        self.sign.assert_not_called()

    def test_dependency_depth_is_order_independent(self):
        data = candidate()
        entries = data["scriptlets"]
        for i in range(64):
            entries.append({
                **entries[0],
                "name": f"helper{i}.fn",
                "aliases": [],
                "dependencies": [entries[-1]["name"]],
            })
        signer.validate_dependencies(entries[:-1])
        for order in (entries, entries[::-1]):
            with self.assertRaisesRegex(ValueError, "deep"):
                signer.sign_manifest({**data, "scriptlets": order}, self.keys)
        self.sign.assert_not_called()

    def test_invalid_pins(self):
        for changes in [
            {"azure": ""},
            {"yubikey": self.pins["azure"]},
            {"yubikey": 1},
            {"yubikey": "AA=="},
            {"other": ""},
        ]:
            self.path.write_text(json.dumps({**self.pins, **changes}))
            with self.assertRaises(ValueError):
                signer.load_keys()

    def test_signing_requires_explicit_recovery_and_correct_key(self):
        for flags in ([], ["--signer", "azure"]):
            args = [SPEC.origin, "--input", "in", "--output", "out", *flags]
            with patch.object(sys, "argv", args), patch.object(sys, "stderr"):
                with self.assertRaises(SystemExit) as error:
                    signer.main()
                self.assertEqual(error.exception.code, 2)
        with self.assertRaisesRegex(ValueError, "No yubikey"):
            signer.sign_manifest(candidate(), signer.load_keys())
        self.sign.assert_not_called()
        self.sign.side_effect = None
        self.sign.return_value = bytes(512)
        with self.assertRaises(InvalidSignature):
            signer.sign_manifest(candidate(), self.keys)

    def test_recovery_check_only_signs_a_local_challenge(self):
        recovery = self.sign
        with patch.object(sys, "argv", [SPEC.origin, "--check-yubikey"]), patch.object(
            sys, "stderr"
        ), patch.object(sys, "stdout"):
            self.assertEqual(signer.main(), 1)
            recovery.assert_not_called()
            self.path.write_text(
                json.dumps({**self.pins, "yubikey": pin(self.keys["yubikey"])})
            )
            recovery.side_effect = None
            recovery.return_value = bytes(512)
            self.assertEqual(signer.main(), 1)
            recovery.side_effect = self.sign_recovery
            self.assertEqual(signer.main(), 0)
            first, second = recovery.call_args_list
            self.assertNotEqual(first.args[0], second.args[0])
            self.assertTrue(
                second.args[0].startswith(b"Waterfox blocker recovery check\0")
            )
            self.assertEqual(second.args[1], self.keys["yubikey"])
        self.assertEqual(list(self.path.parent.iterdir()), [self.path])

    def test_existing_output_is_never_replaced(self):
        args = [
            SPEC.origin,
            "--signer",
            "yubikey",
            "--input",
            str(self.path),
            "--output",
            str(self.path),
        ]
        with patch.object(sys, "argv", args), patch.object(sys, "stderr"):
            self.assertEqual(signer.main(), 1)
        self.assertEqual(signer.read_json(self.path), self.pins)
        self.sign.assert_not_called()

    def test_explicit_recovery_signer(self):
        self.path.write_text(
            json.dumps({name: pin(key) for name, key in self.keys.items()})
        )
        source = self.path.with_name("candidate.json")
        source.write_text(json.dumps(candidate()))
        output = self.path.with_name("manifest.json")
        args = [
            SPEC.origin,
            "--signer",
            "yubikey",
            "--input",
            str(source),
            "--output",
            str(output),
        ]
        with patch.object(sys, "argv", args), patch.object(sys, "stdout"):
            self.assertEqual(signer.main(), 0)
        self.assertEqual(
            signer.verify_manifest(signer.read_json(output), self.keys), "yubikey"
        )


@unittest.skipIf(piv is None, "Install yubikey-manager to test PIV operations")
class YubiKeyTests(SigningFixture):
    def setUp(self):
        super().setUp()
        self.unlock = self.enterContext(patch.object(piv, "unlock"))
        self.devices = self.enterContext(
            patch.object(piv, "list_all_devices", return_value=[])
        )

    def device(self):
        device = Mock(spec=piv.PivSession)
        device.get_slot_metadata.return_value = SimpleNamespace(
            generated=True,
            public_key=self.keys["yubikey"],
            key_type=piv.KEY_TYPE.RSA4096,
            pin_policy=piv.PIN_POLICY.ALWAYS,
            touch_policy=piv.TOUCH_POLICY.ALWAYS,
        )
        self.enterContext(
            patch.object(piv, "session", return_value=nullcontext(device))
        )
        return device

    def test_recovery_signing(self):
        device = self.device()
        device.sign.side_effect = lambda slot, kind, data, algorithm, pad: (
            self.recovery.sign(data, pad, algorithm)
        )
        envelope = signer.sign_manifest(candidate(), self.keys)
        self.assertEqual(signer.verify_manifest(envelope, self.keys), "yubikey")
        self.assertEqual(device.sign.call_args.args[:2], (0x82, piv.KEY_TYPE.RSA4096))
        self.unlock.assert_called_once_with(device)

    def test_wrong_key_or_policy_does_not_prompt(self):
        device = self.device()
        metadata = device.get_slot_metadata.return_value
        for field, value in [
            ("public_key", self.keys["azure"]),
            ("generated", False),
            ("pin_policy", piv.PIN_POLICY.ONCE),
            ("touch_policy", piv.TOUCH_POLICY.CACHED),
        ]:
            with patch.object(metadata, field, value), self.assertRaises(ValueError):
                piv.sign(b"test", self.keys["yubikey"])
        self.unlock.assert_not_called()
        device.sign.assert_not_called()

    def test_no_tty_or_ambiguous_device(self):
        with patch.object(
            sys.stdin, "isatty", return_value=False
        ), self.assertRaisesRegex(ValueError, "terminal"):
            piv.enroll(self.path)
        self.devices.assert_not_called()
        for devices in [[], [Mock(), Mock()]]:
            self.devices.return_value = devices
            with patch.object(
                sys.stdin, "isatty", return_value=True
            ), self.assertRaisesRegex(ValueError, "exactly one"):
                piv.enroll(self.path)
        self.unlock.assert_not_called()

    def test_occupied_or_unreadable_slot_never_prompts(self):
        device = self.device()
        with self.assertRaisesRegex(ValueError, "occupied"):
            piv.enroll(self.path)
        device.get_slot_metadata.side_effect = piv.ApduError(
            b"", piv.SW.REFERENCE_DATA_NOT_FOUND
        )
        with self.assertRaisesRegex(ValueError, "occupied"):
            piv.enroll(self.path)
        device.get_certificate.side_effect = piv.ApduError(b"", 0x6982)
        with self.assertRaises(piv.ApduError):
            piv.enroll(self.path)
        self.unlock.assert_not_called()
        device.generate_key.assert_not_called()
        self.assertEqual(signer.read_json(self.path), self.pins)

    def test_enroll_only_empty_slot_and_pin_public_key(self):
        device = self.device()
        missing = piv.ApduError(b"", piv.SW.REFERENCE_DATA_NOT_FOUND)
        device.get_slot_metadata.side_effect = [
            missing,
            missing,
            missing,
            device.get_slot_metadata.return_value,
        ]
        device.get_certificate.side_effect = piv.ApduError(b"", piv.SW.FILE_NOT_FOUND)
        device.generate_key.return_value = self.keys["yubikey"]
        info = self.enterContext(patch.object(piv, "get_pivman_data")).return_value
        info.has_stored_key = False
        with self.assertRaisesRegex(ValueError, "PIN-protected"):
            piv.enroll(self.path)
        self.unlock.assert_not_called()
        info.has_stored_key = True
        with patch("builtins.input", return_value="82"), patch.object(
            piv, "get_pivman_protected_data"
        ) as protected:
            piv.enroll(self.path)
        device.authenticate.assert_called_once_with(protected.return_value.key)
        device.generate_key.assert_called_once_with(
            0x82, piv.KEY_TYPE.RSA4096, piv.PIN_POLICY.ALWAYS, piv.TOUCH_POLICY.ALWAYS
        )
        self.assertEqual(signer.load_keys(), self.keys)
        with self.assertRaisesRegex(ValueError, "already pinned"):
            piv.enroll(self.path)
        self.unlock.assert_called_once_with(device)

    def test_enrollment_reserves_output_before_generation(self):
        temporary = self.path.with_suffix(".json.tmp")
        temporary.write_bytes(b"busy")
        with patch.object(piv, "generate_key") as generate, self.assertRaises(
            FileExistsError
        ):
            piv.enroll(self.path)
        generate.assert_not_called()
        self.assertEqual(temporary.read_bytes(), b"busy")
        self.assertEqual(signer.read_json(self.path), self.pins)
