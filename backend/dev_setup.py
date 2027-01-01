"""Create the certificates and the device secret for local development."""

import argparse
import secrets
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.x509.oid import ExtendedKeyUsageOID, NameOID

SERVER_NAME = "bmo-dev.local"
DEFAULT_DIR = Path(__file__).parent / ".local"


def _name(common_name: str) -> x509.Name:
    return x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, common_name)])


def _key_usage(*, sign_data: bool, sign_certificates: bool) -> x509.KeyUsage:
    return x509.KeyUsage(
        digital_signature=sign_data,
        key_cert_sign=sign_certificates,
        content_commitment=False,
        key_encipherment=False,
        data_encipherment=False,
        key_agreement=False,
        crl_sign=False,
        encipher_only=False,
        decipher_only=False,
    )


def create_files() -> dict[str, bytes]:
    now = datetime.now(timezone.utc)
    ca_name = _name("BMO development CA")
    ca_key = ec.generate_private_key(ec.SECP256R1())
    server_key = ec.generate_private_key(ec.SECP256R1())

    def builder(subject: x509.Name, public_key) -> x509.CertificateBuilder:
        return (
            x509.CertificateBuilder()
            .subject_name(subject)
            .issuer_name(ca_name)
            .public_key(public_key)
            .serial_number(x509.random_serial_number())
            # Yesterday, so that a clock that is a little behind still works.
            .not_valid_before(now - timedelta(days=1))
            .not_valid_after(now + timedelta(days=90))
            .add_extension(
                x509.SubjectKeyIdentifier.from_public_key(public_key), critical=False
            )
            .add_extension(
                x509.AuthorityKeyIdentifier.from_issuer_public_key(ca_key.public_key()),
                critical=False,
            )
        )

    ca = (
        builder(ca_name, ca_key.public_key())
        .add_extension(x509.BasicConstraints(ca=True, path_length=0), critical=True)
        .add_extension(
            _key_usage(sign_data=False, sign_certificates=True), critical=True
        )
        .sign(ca_key, hashes.SHA256())
    )
    server = (
        builder(_name(SERVER_NAME), server_key.public_key())
        .add_extension(x509.BasicConstraints(ca=False, path_length=None), critical=True)
        .add_extension(
            _key_usage(sign_data=True, sign_certificates=False), critical=True
        )
        .add_extension(
            x509.ExtendedKeyUsage([ExtendedKeyUsageOID.SERVER_AUTH]), critical=False
        )
        .add_extension(
            x509.SubjectAlternativeName([x509.DNSName(SERVER_NAME)]), critical=False
        )
        .sign(ca_key, hashes.SHA256())
    )

    # The CA key is not in this list on purpose: without it nobody can sign
    # another certificate that the device would trust.
    return {
        "ca.pem": ca.public_bytes(serialization.Encoding.PEM),
        "ca.der": ca.public_bytes(serialization.Encoding.DER),
        "server.pem": server.public_bytes(serialization.Encoding.PEM),
        "server.key": server_key.private_bytes(
            serialization.Encoding.PEM,
            serialization.PrivateFormat.PKCS8,
            serialization.NoEncryption(),
        ),
        "device.env": (
            f"BMO_SERVER_NAME={SERVER_NAME}\n"
            "BMO_SERVER_PORT=8443\n"
            f"BMO_DEVICE_SECRET={secrets.token_urlsafe(32)}\n"
            "BMO_CA_FILE=ca.der\n"
        ).encode("ascii"),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dir", type=Path, default=DEFAULT_DIR)
    parser.add_argument(
        "--force", action="store_true", help="replace the existing files"
    )
    args = parser.parse_args()

    files = create_files()
    existing = [name for name in files if (args.dir / name).exists()]
    if existing and not args.force:
        sys.exit(f"{args.dir} already has {', '.join(existing)}. Use --force to replace.")

    args.dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    for name, content in files.items():
        path = args.dir / name
        path.unlink(missing_ok=True)  # a new file, so that no old permission stays
        path.touch(mode=0o600)
        path.write_bytes(content)
    print(f"Created {', '.join(files)} in {args.dir}")


if __name__ == "__main__":
    main()
