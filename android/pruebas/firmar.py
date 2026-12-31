"""Firma un PDF con un certificado ficticio, para la prueba de ida y vuelta."""
import sys, datetime
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa
from pyhanko.sign import signers, fields
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
k = rsa.generate_private_key(65537, 2048)
n = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, 'JUAN EJEMPLO PÉREZ'), x509.NameAttribute(x509.NameOID.TITLE, 'ABOGADO')])
h = datetime.datetime.now(datetime.timezone.utc)
c = x509.CertificateBuilder().subject_name(n).issuer_name(n).public_key(k.public_key()).serial_number(7).not_valid_before(h - datetime.timedelta(1)).not_valid_after(h + datetime.timedelta(30)).sign(k, hashes.SHA256())
p = serialization.pkcs12.serialize_key_and_certificates(b'p', k, c, None, serialization.BestAvailableEncryption(b'p'))
open('/tmp/f.p12', 'wb').write(p)
s = signers.SimpleSigner.load_pkcs12('/tmp/f.p12', passphrase=b'p')
with open(sys.argv[1], 'rb') as e, open(sys.argv[2], 'wb') as o:
    w = IncrementalPdfFileWriter(e)
    signers.PdfSigner(signers.PdfSignatureMetadata(field_name='Firma', md_algorithm='sha256'), signer=s, new_field_spec=fields.SigFieldSpec('Firma', on_page=0, box=(320, 90, 520, 150))).sign_pdf(w, output=o)
