"""Opaque wire fixtures for server validation. These are not a client encryption implementation."""

import base64
import secrets
import subprocess

from check_mysql import local_openssl


def public_key():
    # Use the disposable TLS fixture's OpenSSL to produce a valid X25519 recipient.
    openssl = local_openssl()
    pair = subprocess.run([openssl, "genpkey", "-algorithm", "X25519"], capture_output=True, check=True)
    public = subprocess.run([openssl, "pkey", "-pubout", "-outform", "DER"],
                            input=pair.stdout, capture_output=True, check=True).stdout
    assert public[:-32] == bytes.fromhex("302a300506032b656e032100")
    return public[-32:]


def publish(client):
    key = public_key()
    client.call("publish_device_key", public_key=key)
    client.public_key = key
    return key


def devices(client, peer):
    rows = client.call("get_device_keys", peer_id=peer).devices
    keys = [row.public_key for row in rows]
    assert keys == sorted(set(keys)) and client.public_key in keys
    return rows


def envelope(client, peer, file_id=b""):
    keys = [dict(public_key=row.public_key, encapsulated=secrets.token_bytes(32),
                 wrapped_key=secrets.token_bytes(48)) for row in devices(client, peer)]
    return dict(sender_key=client.public_key, keys=keys, ciphertext=secrets.token_bytes(56), file_id=file_id)


def draft(client, message):
    encoded = client.frames.encode("SealedMessage", message, client.layer)
    return "e2e1:" + base64.b64encode(encoded).decode("ascii")
