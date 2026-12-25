#!/usr/bin/env python3
"""Compares signatures with pyHanko and Poppler's pdfsig: files that pyHanko signed are read by blood-pdf, and files that blood-pdf signed
are read by the other two.

    pip install pyhanko pikepdf
    python3 tools/check_signatures.py path/to/blood-pdf

All keys and certificates are thrown away with the folder they are made in. The exit code is 1 when an answer differs from the expected one.
"""
import datetime, io, logging, os, pathlib, re, shutil, subprocess, sys, tempfile

BLOOD = str(pathlib.Path(sys.argv[1]).resolve())
FOLDER = tempfile.TemporaryDirectory()
os.chdir(FOLDER.name)
logging.disable(logging.CRITICAL)

# ---- Keys and certificates ----
from cryptography import x509
from cryptography.x509.oid import NameOID, ExtendedKeyUsageOID as EKU
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import rsa, ec, ed25519
from cryptography.hazmat.primitives.serialization import pkcs12
U=datetime.timezone.utc
now=datetime.datetime.now(U).replace(microsecond=0)
def name(cn): return x509.Name([x509.NameAttribute(NameOID.COUNTRY_NAME,"IN"),x509.NameAttribute(NameOID.ORGANIZATION_NAME,"Blood PDF Tests"),x509.NameAttribute(NameOID.COMMON_NAME,cn)])
def cert(cn,key,icn,ikey,ca=False,frm=-400,to=800,eku=None,usage=None,h=hashes.SHA256(),crit=None):
    b=x509.CertificateBuilder().subject_name(name(cn)).issuer_name(name(icn)).public_key(key.public_key()).serial_number(x509.random_serial_number()).not_valid_before(now+datetime.timedelta(days=frm)).not_valid_after(now+datetime.timedelta(days=to))
    b=b.add_extension(x509.BasicConstraints(ca,None),True)
    b=b.add_extension(x509.SubjectKeyIdentifier.from_public_key(key.public_key()),False).add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(ikey.public_key()),False)
    b=b.add_extension(x509.KeyUsage(digital_signature=not ca,content_commitment=not ca,key_encipherment=False,data_encipherment=False,key_agreement=False,key_cert_sign=ca,crl_sign=ca,encipher_only=False,decipher_only=False),True)
    if eku: b=b.add_extension(x509.ExtendedKeyUsage(eku),True)
    return b.sign(ikey, None if isinstance(ikey,ed25519.Ed25519PrivateKey) else h)
def pem(c): return c.public_bytes(serialization.Encoding.PEM)
def kpem(k): return k.private_bytes(serialization.Encoding.PEM,serialization.PrivateFormat.PKCS8,serialization.NoEncryption())
def R(n=2048): return rsa.generate_private_key(65537,n)
rk=R(3072); root=cert("Test Root",rk,"Test Root",rk,ca=True)
ik=ec.generate_private_key(ec.SECP384R1()); inter=cert("Test Issuer",ik,"Test Root",rk,ca=True)
keys={"rsa":R(),"p256":ec.generate_private_key(ec.SECP256R1()),"p384":ec.generate_private_key(ec.SECP384R1()),"ed":ed25519.Ed25519PrivateKey.generate(),"p521":ec.generate_private_key(ec.SECP521R1())}
open("root.pem","wb").write(pem(root)); open("inter.pem","wb").write(pem(inter)); open("interkey.pem","wb").write(kpem(ik)); open("rootkey.pem","wb").write(kpem(rk))
for n,k in keys.items():
    c=cert("Asha Signer "+n,k,"Test Issuer",ik,h=hashes.SHA384())
    open(n+".pem","wb").write(pem(c)+pem(inter)); open(n+".key","wb").write(kpem(k))
    open(n+".p12","wb").write(pkcs12.serialize_key_and_certificates(b"me",k,c,[inter],serialization.BestAvailableEncryption(b"secret")))
k=keys["rsa"]
open("old.pem","wb").write(pem(cert("Asha Expired",k,"Test Issuer",ik,frm=-400,to=-10))+pem(inter))
open("web.pem","wb").write(pem(cert("web only",k,"Test Issuer",ik,eku=[EKU.SERVER_AUTH]))+pem(inter))
open("self.pem","wb").write(pem(cert("Self Made",k,"Self Made",k)))
tk=R(); open("tsa.pem","wb").write(pem(cert("Test Clock",tk,"Test Root",rk,eku=[EKU.TIME_STAMPING]))); open("tsa.key","wb").write(kpem(tk))
# revocation lists
leaf=x509.load_pem_x509_certificate(open("rsa.pem","rb").read())
def crl(icn,ikey,serials,d=-20): 
    b=x509.CertificateRevocationListBuilder().issuer_name(name(icn)).last_update(now-datetime.timedelta(days=1)).next_update(now+datetime.timedelta(days=30))
    for s in serials: b=b.add_revoked_certificate(x509.RevokedCertificateBuilder().serial_number(s).revocation_date(now+datetime.timedelta(days=d)).build())
    return b.sign(ikey,hashes.SHA256()).public_bytes(serialization.Encoding.DER)
open("root.crl","wb").write(crl("Test Root",rk,[])); open("inter.crl","wb").write(crl("Test Issuer",ik,[])); open("inter-revoked.crl","wb").write(crl("Test Issuer",ik,[leaf.serial_number]))
from cryptography.x509 import ocsp
b=ocsp.OCSPResponseBuilder().add_response(cert=leaf,issuer=inter,algorithm=hashes.SHA1(),cert_status=ocsp.OCSPCertStatus.GOOD,this_update=now,next_update=now+datetime.timedelta(days=7),revocation_time=None,revocation_reason=None).responder_id(ocsp.OCSPResponderEncoding.HASH,inter)
open("leaf.ocsp","wb").write(b.sign(ik,hashes.SHA256()).public_bytes(serialization.Encoding.DER))

def run(*a, **env): return subprocess.run(a, capture_output=True, text=True, env=os.environ | env)
run("openssl", "pkcs12", "-export", "-legacy", "-inkey", "rsa.key", "-in", "rsa.pem", "-out", "legacy.p12", "-passout", "pass:secret", "-certpbe", "PBE-SHA1-RC2-40", "-keypbe", "PBE-SHA1-3DES")
run("openssl", "pkcs8", "-topk8", "-in", "rsa.key", "-out", "rsa.enc.key", "-passout", "pass:secret")
run("openssl", "rsa", "-in", "rsa.key", "-traditional", "-out", "rsa.trad.key")
run("openssl", "ec", "-in", "p256.key", "-out", "p256.sec1.key")

# ---- Files that pyHanko signs ----
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.validation import validate_pdf_signature
from pyhanko.sign import signers, fields, timestamps
from pyhanko.sign.signers.pdf_signer import PdfSignatureMetadata
from pyhanko.sign.fields import SigSeedSubFilter, MDPPerm, SigFieldSpec
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter as W
from pyhanko.pdf_utils import generic
from pyhanko.keys import load_cert_from_pemder, load_private_key_from_pemder
from pyhanko_certvalidator import ValidationContext
from pyhanko_certvalidator.registry import SimpleCertificateStore
import pikepdf
from asn1crypto import crl, ocsp
def base(n=2):
    p=pikepdf.new()
    for i in range(n):
        p.add_blank_page(page_size=(300,400))
        p.pages[i].Contents=p.make_stream(b"0 0 1 rg 50 50 100 %d re f"%(100+i*20))
    f=p.make_indirect(pikepdf.Dictionary(Type=pikepdf.Name.Annot,Subtype=pikepdf.Name.Widget,FT=pikepdf.Name.Tx,T="a",V="x",Rect=[10,300,200,330],DA="/Helv 12 Tf 0 g",F=4))
    p.pages[0].Annots=p.make_indirect(pikepdf.Array([f]))
    p.Root.AcroForm=p.make_indirect(pikepdf.Dictionary(Fields=[f],DA="/Helv 12 Tf 0 g",DR=pikepdf.Dictionary(Font=pikepdf.Dictionary(Helv=pikepdf.Dictionary(Type=pikepdf.Name.Font,Subtype=pikepdf.Name.Type1,BaseFont=pikepdf.Name.Helvetica)))))
    b=io.BytesIO(); p.save(b,static_id=True); return b.getvalue()
B=base(); open("base.pdf","wb").write(B)
def S(n,pss=False,key=None):
    certs=[c for c in __import__('pyhanko.keys',fromlist=['x']).load_certs_from_pemder([n+".pem"])]
    reg=SimpleCertificateStore(); reg.register_multiple(certs[1:])
    return signers.SimpleSigner(signing_cert=certs[0],signing_key=load_private_key_from_pemder((key or n)+".key",None),cert_registry=reg,prefer_pss=pss)
root=load_cert_from_pemder("root.pem"); inter=load_cert_from_pemder("inter.pem")
tsa=timestamps.DummyTimeStamper(tsa_cert=load_cert_from_pemder("tsa.pem"),tsa_key=load_private_key_from_pemder("tsa.key",None))
def sign(data,signer,out,field="Sig1",ts=None,**kw):
    meta=PdfSignatureMetadata(field_name=field,**kw)
    o=signers.PdfSigner(meta,signer=signer,timestamper=ts).sign_pdf(W(io.BytesIO(data)))
    d=o.getvalue(); open(out,"wb").write(d); return d
A=dict(subfilter=SigSeedSubFilter.ADOBE_PKCS7_DETACHED); P=dict(subfilter=SigSeedSubFilter.PADES)
def rd(n): return open(n,"rb").read()
plain=sign(B,S("rsa"),"t_rsa.pdf",reason="I agree",location="Pune",**A)
sign(B,S("rsa",True),"t_pss.pdf",**P)
for n in ("p256","p384","ed"): sign(B,S(n),f"t_{n}.pdf",**P)
sign(B,S("p521"),"t_p521.pdf",**P)
sign(B,S("rsa"),"t_sha512.pdf",md_algorithm="sha512",**P)
sign(B,S("rsa"),"t_sha1.pdf",md_algorithm="sha1",**A)
sign(B,S("old",key="rsa"),"t_expired.pdf",**A)
sign(B,S("web",key="rsa"),"t_web.pdf",**A)
sign(B,S("self",key="rsa"),"t_self.pdf",**A)
st=sign(B,S("rsa"),"t_stamp.pdf",ts=tsa,**P)
sign(plain,S("p256"),"t_two.pdf",field="Sig2",**P)
sign(plain,signers.PdfTimeStamper(tsa),"x") if False else None
cert2=sign(B,S("rsa"),"t_cert2.pdf",certify=True,docmdp_permissions=MDPPerm.FILL_FORMS,**P)
cert1=sign(B,S("rsa"),"t_cert1.pdf",certify=True,docmdp_permissions=MDPPerm.NO_CHANGES,**P)
def fill(data,out,what="fill"):
    w=W(io.BytesIO(data)); 
    pg=w.root["/Pages"]["/Kids"][0]; pr=w.root["/Pages"]["/Kids"].raw_get(0).get_object()
    if what=="fill": f=w.root["/AcroForm"]["/Fields"][0]; f["/V"]=generic.pdf_string("changed"); w.update_container(f)
    if what=="content":
        s=generic.StreamObject(stream_data=b"1 0 0 rg 0 0 300 400 re f"); pr["/Contents"]=w.add_object(s); w.update_container(pr)
    if what=="rect": f=w.root["/AcroForm"]["/Fields"][0]; f["/Rect"]=generic.ArrayObject(map(generic.NumberObject,(0,0,300,400))); w.update_container(f)
    if what=="note":
        n=w.add_object(generic.DictionaryObject({generic.pdf_name("/Type"):generic.pdf_name("/Annot"),generic.pdf_name("/Subtype"):generic.pdf_name("/Square"),generic.pdf_name("/Rect"):generic.ArrayObject(map(generic.NumberObject,(20,20,60,60)))}))
        pr["/Annots"].append(n); w.update_container(pr["/Annots"])
    b=io.BytesIO(); w.write(b); open(out,"wb").write(b.getvalue()); return b.getvalue()
fill(plain,"t_filled.pdf"); fill(plain,"t_content.pdf","content"); fill(plain,"t_rect.pdf","rect"); fill(plain,"t_note.pdf","note")
fill(cert2,"t_cert2_filled.pdf"); fill(cert1,"t_cert1_filled.pdf"); fill(cert2,"t_cert2_note.pdf","note")
i=plain.index(b"re\nf") if b"re\nf" in plain else plain.index(b"(x)") ; t=bytearray(plain); t[i+1]^=1; open("t_tampered.pdf","wb").write(t)
# long-term: revocation data kept in the file, with a document timestamp
crls=[crl.CertificateList.load(rd("root.crl")),crl.CertificateList.load(rd("inter.crl"))]
def vc(c=crls,oc=[]): return ValidationContext(trust_roots=[root],crls=c,ocsps=oc,other_certs=[inter],allow_fetching=False,revocation_mode="soft-fail")
sign(B,S("rsa"),"t_ltv.pdf",ts=tsa,embed_validation_info=True,validation_context=vc(),use_pades_lta=False,**P)
sign(B,S("rsa"),"t_lta.pdf",ts=tsa,embed_validation_info=True,validation_context=vc(),use_pades_lta=True,**P)
sign(B,S("rsa"),"t_adbe_rev.pdf",ts=tsa,embed_validation_info=True,validation_context=vc(),**A)
sign(B,S("rsa"),"t_ocsp.pdf",ts=tsa,embed_validation_info=True,validation_context=vc([crls[0]],[ocsp.OCSPResponse.load(rd("leaf.ocsp"))]),**P)
# revoked: put the bad list in by hand
from pyhanko.sign.validation.dss import DocumentSecurityStore as D
b=io.BytesIO(st); D.add_dss(b,None,certs=[inter],crls=[crls[0],crl.CertificateList.load(rd("inter-revoked.crl"))]) if hasattr(D,"add_dss") else None; open("t_revoked.pdf","wb").write(b.getvalue())

# ---- Files that blood-pdf signs ----
b = pikepdf.open("base.pdf")
b.save("in_streams.pdf", object_stream_mode=pikepdf.ObjectStreamMode.generate)
b.save("in_aes256.pdf", encryption=pikepdf.Encryption(owner="o", user="", R=6))
b.save("in_aes128.pdf", encryption=pikepdf.Encryption(owner="o", user="", R=4))
b.save("in_rc4.pdf", encryption=pikepdf.Encryption(owner="o", user="", R=3, aes=False, metadata=False))
b.pages[0].Rotate = 90
b.save("in_turned.pdf")
del b.Root.AcroForm
del b.pages[0].Annots
b.save("in_noform.pdf")
w = W(open("base.pdf", "rb"))
fields.append_signature_field(w, SigFieldSpec("Boss", box=(20, 200, 200, 260)))
with open("in_field.pdf", "wb") as f: w.write(f)

wrong = 0
def say(good, *text):
    global wrong
    wrong += not good
    print("ok   " if good else "WRONG", *text)

def blood_signs(source, out, key, *options, password="secret"):
    return run(BLOOD, source, "1", "sign", out, key, *options, BLOOD_PDF_KEY_PASSWORD=password)

def hanko(path):
    """pyHanko's answers, one for each signature: intact and sound, trusted, and its allowed changes."""
    r = PdfFileReader(open(path, "rb"), strict=True)
    if r.encrypted: r.decrypt("")
    out = []
    for s in r.embedded_regular_signatures:
        try: v = validate_pdf_signature(s, ValidationContext(trust_roots=[root], allow_fetching=False, revocation_mode="soft-fail"))
        except Exception as e: out.append((None, type(e).__name__)); continue
        out.append((v.intact and v.valid, v.bottom_line))
    return out

def blood(path):
    r = run(BLOOD, path, "0", "signatures", BLOOD_PDF_TRUST="root.pem")
    return re.findall(r"^(valid|unsure|invalid): ", r.stdout, re.M), r.stdout

print("Signed by pyHanko, read by blood-pdf")
EXPECTED = {
    "t_adbe_rev": "valid",
    "t_cert1": "unsure",
    "t_cert1_filled": "invalid",
    "t_cert2": "unsure",
    "t_cert2_filled": "unsure",
    "t_cert2_note": "invalid",
    "t_content": "invalid",
    "t_ed": "unsure",
    "t_expired": "unsure",
    "t_filled": "unsure",
    "t_lta": "valid valid",
    "t_ltv": "valid",
    "t_note": "unsure",
    "t_ocsp": "valid",
    "t_p256": "unsure",
    "t_p384": "unsure",
    "t_p521": "unsure",
    "t_pss": "unsure",
    "t_rect": "invalid",
    "t_revoked": "invalid",
    "t_rsa": "unsure",
    "t_self": "unsure",
    "t_sha1": "unsure",
    "t_sha512": "unsure",
    "t_stamp": "unsure",
    "t_tampered": "invalid",
    "t_two": "unsure unsure",
    "t_web": "unsure",
}
for name, verdicts in EXPECTED.items():
    got, text = blood(name + ".pdf")
    theirs = [i for i, _ in hanko(name + ".pdf")]
    ours = [t == "ok" for t in re.findall(r"^  (ok|FAILED|not checked): The signed part", text, re.M)]
    say(got == verdicts.split(), name, "is", ", ".join(got))
    if name != "t_p521": say(ours[:len(theirs)] == theirs, name, "intact: ours", ours, "pyHanko", theirs)
    if shutil.which("pdfsig"):
        # Its NSS does not know Ed25519, and it does not check timestamps of the whole document.
        text = run("pdfsig", "-nocert", name + ".pdf").stdout
        good = [l.endswith("Signature is Valid.") for l in re.findall(r"Signature Validation: .*", text)]
        if name != "t_ed": say(good[:len(theirs)] == theirs, name, "intact: pdfsig", good)

print("Signed by blood-pdf, read by pyHanko and pdfsig")
MADE = [("base.pdf", f"s_{k}.pdf", f"{k}.p12", ["at=20,20,180,70", "reason=Größe ✓", "place=Pune"]) for k in ("rsa", "p256", "p384", "ed", "legacy")]
MADE += [(f"in_{k}.pdf", f"s_{k}.pdf", "rsa.p12", ["at=20,20,180,70", "reason=Yes"]) for k in ("streams", "aes256", "aes128", "rc4", "turned", "noform")]
MADE += [("base.pdf", f"s_{k}.pdf", k + ".key", [f"certs={k.split('.')[0]}.pem"]) for k in ("rsa.enc", "rsa.trad", "p256.sec1")]
MADE += [
    ("in_field.pdf", "s_field.pdf", "rsa.p12", ["field=Boss"]), ("base.pdf", "s_certified.pdf", "rsa.p12", ["permits=2"]),
    ("s_rsa.pdf", "s_twice.pdf", "p256.p12", []), ("s_twice.pdf", "s_thrice.pdf", "p384.p12", ["at=20,90,180,140"]),
    ("t_rsa.pdf", "s_after.pdf", "p384.p12", []), ("t_cert2.pdf", "s_after_certified.pdf", "p256.p12", []),
]
for source, out, key, options in MADE:
    r = blood_signs(source, out, key, *options)
    if r.returncode: say(False, out, r.stderr.strip()); continue
    before, after = open(source, "rb").read(), open(out, "rb").read()
    say(after.startswith(before), out, "only adds to the file")
    answers = hanko(out)
    say(all(a == (True, True) for a in answers), out, "pyHanko:", len(answers), "good" if all(a == (True, True) for a in answers) else answers)
    say("invalid" not in blood(out)[0], out, "blood-pdf:", blood(out)[0])
    if shutil.which("pdfsig") and "_ed" not in out:  # Poppler's NSS does not know Ed25519.
        text = run("pdfsig", "-nocert", out).stdout
        say(text.count("Signature is Valid.") == len(answers), out, "pdfsig:", text.count("Signature is Valid."), "good")

print("Refused by blood-pdf")
for why, a, password in [
    ("certified as final", ("t_cert1.pdf", "n.pdf", "rsa.p12"), "secret"), ("wrong password", ("base.pdf", "n.pdf", "rsa.p12"), "no"),
    ("wrong password, old file", ("base.pdf", "n.pdf", "legacy.p12"), "no"), ("another key's certificate", ("base.pdf", "n.pdf", "rsa.key", "certs=p256.pem"), ""),
    ("certificate ran out", ("base.pdf", "n.pdf", "rsa.key", "certs=old.pem"), ""), ("field already signed", ("s_field.pdf", "n.pdf", "rsa.p12", "field=Boss"), "secret"),
    ("not a certificate", ("base.pdf", "n.pdf", "base.pdf"), ""), ("the output is there already", ("base.pdf", "s_rsa.pdf", "rsa.p12"), "secret"),
]:
    r = blood_signs(*a, password=password)
    say(r.returncode == 1 and not os.path.exists("n.pdf"), why + ":", r.stderr.strip())
print(wrong, "wrong")
sys.exit(wrong > 0)
