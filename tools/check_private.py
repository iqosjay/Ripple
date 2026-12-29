"""Round-trip sealed messages between two sets of five logins on a disposable loopback server."""
import os
import subprocess

from check_calls import main
from check_drafts import operation
from check_email import register
from check_mysql import ROOT, single_pixel_jpeg


def suite(server, connect, listener, *, binaries, folder, tls):
    with server() as port, connect(port) as first, connect(port) as second:
        _, address_a, password_a = register(first, listener)
        uid_b, address_b, password_b = register(second, listener)
        request = first.call("request_contact", target_id=uid_b, operation_id=operation()).contact
        second.call("decide_contact", application_id=request.application_id, accept=True, operation_id=operation())
        path = folder / "pixel.jpg"
        path.write_bytes(single_pixel_jpeg())
        env = dict(os.environ, RIPPLE_TEST_PORT=str(port), RIPPLE_TEST_CA=str(tls / "ca.pem"),
                   RIPPLE_TEST_A_EMAIL=address_a.decode(), RIPPLE_TEST_A_PASSWORD=password_a.decode(),
                   RIPPLE_TEST_B_EMAIL=address_b.decode(), RIPPLE_TEST_B_PASSWORD=password_b.decode(),
                   RIPPLE_TEST_JPEG=str(path))
        subprocess.run(["cargo", "test", "--locked", "-p", "ripple-client-core", "--test", "private",
                        "--", "--ignored", "--exact", "private_messages"], cwd=ROOT, env=env, check=True, timeout=300)


if __name__ == "__main__":
    main(suite, __doc__)
