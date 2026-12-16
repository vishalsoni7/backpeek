#!/usr/bin/env python3
"""
Generate small, realistic iPhone backups for BackPeek's tests:

  src-tauri/tests/fixtures/plain/<UDID>/      unencrypted backup
  src-tauri/tests/fixtures/encrypted/<UDID>/  encrypted backup, password "backpeek-test"

The encrypted backup uses Apple's real format (keybag, RFC 3394 key wrapping,
AES-256-CBC per file), with low PBKDF2 iteration counts so tests run fast.
It is checked against the independent `iphone_backup_decrypt` library at the end,
so BackPeek's Rust decryption is tested against a known-good format.

Requires: pip install pycryptodome pillow iphone_backup_decrypt
"""
import hashlib
import io
import os
import plistlib
import shutil
import sqlite3
import struct
import sys
from pathlib import Path

from Crypto.Cipher import AES
from Crypto.Hash import SHA1, SHA256
from Crypto.Protocol.KDF import PBKDF2
from Crypto.Util.Padding import pad

ROOT = Path(__file__).resolve().parent.parent / "src-tauri" / "tests" / "fixtures"
PASSWORD = "backpeek-test"
UDID = "00008101-0000TEST0000BEEF"
DPIC, ITER = 1000, 100  # real backups use 10,000,000 and 10,000
RNG = __import__("random").Random(7)


def rnd(n):
    return bytes(RNG.getrandbits(8) for _ in range(n))


# ---------------------------------------------------------------- RFC 3394 AES key wrap
def aes_wrap(kek, plaintext):
    n = len(plaintext) // 8
    a = b"\xa6" * 8
    r = [plaintext[i * 8:(i + 1) * 8] for i in range(n)]
    ecb = AES.new(kek, AES.MODE_ECB)
    for j in range(6):
        for i in range(n):
            b = ecb.encrypt(a + r[i])
            t = n * j + i + 1
            a = (int.from_bytes(b[:8], "big") ^ t).to_bytes(8, "big")
            r[i] = b[8:]
    return a + b"".join(r)


def cbc_encrypt(key, data):
    return AES.new(key, AES.MODE_CBC, iv=b"\0" * 16).encrypt(pad(data, 16))


# ---------------------------------------------------------------- sample media
def jpeg(color, size=(64, 48), noisy=False):
    from PIL import Image
    buf = io.BytesIO()
    img = Image.new("RGB", size, color)
    if noisy:  # realistic photos don't compress to a few hundred bytes
        img = Image.merge("RGB", [Image.effect_noise(size, 60)] * 3)
    img.save(buf, "JPEG", quality=90)
    return buf.getvalue()


CORE_DATA_EPOCH = 978307200


def make_photos_db():
    """A small Photos.sqlite in the iOS 17 layout. The last album change is left in the
    write-ahead log (Photos.sqlite-wal), like on a real iPhone, to test that it's read."""
    import datetime
    import tempfile
    d = Path(tempfile.mkdtemp())
    db = d / "Photos.sqlite"
    con = sqlite3.connect(db)
    con.executescript("""
        CREATE TABLE ZASSET (Z_PK INTEGER PRIMARY KEY, ZDIRECTORY TEXT, ZFILENAME TEXT, ZDATECREATED REAL,
            ZKIND INTEGER, ZKINDSUBTYPE INTEGER, ZFAVORITE INTEGER, ZHIDDEN INTEGER, ZTRASHEDSTATE INTEGER,
            ZLATITUDE REAL, ZLONGITUDE REAL, ZWIDTH INTEGER, ZHEIGHT INTEGER, ZDURATION REAL,
            ZDEPTHTYPE INTEGER, ZAVALANCHEUUID TEXT);
        CREATE TABLE ZADDITIONALASSETATTRIBUTES (Z_PK INTEGER PRIMARY KEY, ZASSET INTEGER,
            ZCAMERACAPTUREDEVICE INTEGER, ZORIGINALFILENAME TEXT);
        CREATE TABLE ZEXTENDEDATTRIBUTES (Z_PK INTEGER PRIMARY KEY, ZASSET INTEGER, ZCAMERAMAKE TEXT,
            ZCAMERAMODEL TEXT, ZLENSMODEL TEXT, ZISO REAL, ZAPERTURE REAL, ZSHUTTERSPEED REAL, ZFOCALLENGTH REAL);
        CREATE TABLE ZGENERICALBUM (Z_PK INTEGER PRIMARY KEY, ZKIND INTEGER, ZTITLE TEXT, ZTRASHEDSTATE INTEGER);
        CREATE TABLE Z_30ASSETS (Z_30ALBUMS INTEGER, Z_3ASSETS INTEGER, Z_FOK_3ASSETS INTEGER);
    """)

    def ts(y, m, day):
        return datetime.datetime(y, m, day, 10, 30, tzinfo=datetime.timezone.utc).timestamp() - CORE_DATA_EPOCH

    assets = [
        # pk, file, date, kind, subtype, fav, hidden, trashed, lat, lon, w, h, dur, depth, burst
        (1, "IMG_0001.JPG", ts(2023, 8, 15), 0, 0, 1, 0, 0, 26.9124, 75.7873, 4032, 3024, 0, 0, None),
        (2, "IMG_0002.HEIC", ts(2023, 9, 1), 0, 2, 0, 0, 0, -180.0, -180.0, 4032, 3024, 0, 0, None),
        (3, "IMG_0003.MP4", ts(2023, 7, 1), 1, 101, 0, 0, 1, -180.0, -180.0, 1920, 1080, 12.5, 0, None),
        (4, "IMG_0004.PNG", ts(2023, 9, 10), 0, 10, 0, 1, 0, -180.0, -180.0, 1170, 2532, 0, 0, None),
        (5, "IMG_9999.HEIC", ts(2022, 1, 1), 0, 0, 0, 0, 0, -180.0, -180.0, 10, 10, 0, 0, None),  # not in backup
    ]
    for a in assets:
        con.execute("INSERT INTO ZASSET VALUES (?,'DCIM/100APPLE',?,?,?,?,?,?,?,?,?,?,?,?,?,?)", a)
    con.execute("INSERT INTO ZADDITIONALASSETATTRIBUTES VALUES (1, 1, 1, 'IMG_0001.JPG')")  # selfie
    con.execute("INSERT INTO ZEXTENDEDATTRIBUTES VALUES (1, 1, 'Apple', 'iPhone 12 Pro', "
                "'iPhone 12 Pro front camera 4.15mm f/2.2', 64, 2.2, 0.0083, 4.15)")
    con.execute("INSERT INTO ZGENERICALBUM VALUES (10, 2, 'Holidays', 0)")
    con.execute("INSERT INTO ZGENERICALBUM VALUES (11, 2, 'Old album', 1)")  # deleted album
    con.execute("INSERT INTO ZGENERICALBUM VALUES (12, 1552, 'Smart thing', 0)")  # not a user album
    con.execute("INSERT INTO Z_30ASSETS VALUES (10, 1, 1)")
    con.commit()
    con.close()

    con = sqlite3.connect(db)
    con.execute("PRAGMA journal_mode=WAL")
    con.execute("PRAGMA wal_autocheckpoint=0")
    con.execute("INSERT INTO Z_30ASSETS VALUES (10, 2, 2)")  # only in the WAL
    con.commit()
    main, wal = db.read_bytes(), (d / "Photos.sqlite-wal").read_bytes()
    con.close()
    shutil.rmtree(d)
    return main, wal


PHOTOS_DB, PHOTOS_WAL = make_photos_db()

MEDIA = [
    # domain, relativePath, data, mtime
    ("CameraRollDomain", "Media/DCIM/100APPLE/IMG_0001.JPG", jpeg((220, 60, 60)), 1690000000),
    ("CameraRollDomain", "Media/DCIM/100APPLE/IMG_0002.HEIC", b"ftypheic" + rnd(3000), 1691000000),
    ("CameraRollDomain", "Media/DCIM/100APPLE/IMG_0002.MOV", b"ftypqt  " + rnd(5000), 1691000000),  # Live Photo part
    ("CameraRollDomain", "Media/DCIM/100APPLE/IMG_0003.MP4", b"ftypisom" + rnd(70000), 1693000000),
    ("CameraRollDomain", "Media/DCIM/100APPLE/IMG_0004.PNG", rnd(5000), 1694000000),
    ("CameraRollDomain", "Media/PhotoData/Photos.sqlite", PHOTOS_DB, 1694000000),
    ("CameraRollDomain", "Media/PhotoData/Photos.sqlite-wal", PHOTOS_WAL, 1694000000),
    ("CameraRollDomain", "Media/PhotoData/Thumbnails/V2/DCIM/100APPLE/IMG_0001.JPG/5005.JPG", jpeg((10, 10, 10), (32, 24)), 1690000000),
    ("CameraRollDomain", "Media/PhotoData/Thumbnails/V2/DCIM/100APPLE/IMG_0002.HEIC/5005.JPG", jpeg((20, 200, 20), (32, 24)), 1691000000),
    ("AppDomainGroup-group.net.whatsapp.WhatsApp.shared", "Message/Media/919999999999@s.whatsapp.net/a/b/photo1.jpg", jpeg((60, 60, 220), (300, 200), noisy=True), 1692000000),
    ("AppDomainGroup-group.net.whatsapp.WhatsApp.shared", "Message/Media/919999999999@s.whatsapp.net/a/b/photo1.jpg.thumb", rnd(900), 1692000000),
    ("AppDomain-com.example.someapp", "Library/Caches/icon.png", rnd(40000), 1692000000),  # cache: must be skipped
    ("AppDomain-com.example.someapp", "Documents/tiny.png", rnd(200), 1692000000),  # tiny: must be skipped
    ("HomeDomain", "Library/SMS/sms.db", rnd(2000), 1692000000),  # not media
]


def file_blob(size, mtime, protection_class=None, wrapped_key=None):
    obj = {"$class": plistlib.UID(3 if wrapped_key else 2), "Size": size, "LastModified": mtime,
           "Birth": mtime, "Mode": 0o100644, "Flags": 0, "InodeNumber": RNG.getrandbits(32)}
    objects = ["$null", obj]
    if wrapped_key is not None:
        obj["ProtectionClass"] = protection_class
        obj["EncryptionKey"] = plistlib.UID(2)
        objects.append({"NS.data": struct.pack("<L", protection_class) + wrapped_key,
                        "$class": plistlib.UID(4)})
        objects.append({"$classname": "MBFile", "$classes": ["MBFile", "NSObject"]})
        objects.append({"$classname": "NSMutableData", "$classes": ["NSMutableData", "NSData", "NSObject"]})
    else:
        objects.append({"$classname": "MBFile", "$classes": ["MBFile", "NSObject"]})
    return plistlib.dumps({"$version": 100000, "$archiver": "NSKeyedArchiver",
                           "$top": {"root": plistlib.UID(1)}, "$objects": objects}, fmt=plistlib.FMT_BINARY)


def write_info(d, name):
    import datetime
    plistlib.dump({"Device Name": name, "Display Name": name, "Product Type": "iPhone13,3",
                   "Product Version": "17.0", "Last Backup Date": datetime.datetime(2023, 9, 26, 9, 51)},
                  open(d / "Info.plist", "wb"))


def new_db(path):
    con = sqlite3.connect(path)
    con.execute("CREATE TABLE Files (fileID TEXT PRIMARY KEY, domain TEXT, relativePath TEXT, flags INTEGER, file BLOB)")
    con.execute("CREATE TABLE Properties (key TEXT PRIMARY KEY, value BLOB)")
    # a folder row (flags=2) like real backups have
    con.execute("INSERT INTO Files VALUES (?,?,?,?,?)",
                (hashlib.sha1(b"CameraRollDomain-Media/DCIM").hexdigest(), "CameraRollDomain", "Media/DCIM", 2,
                 file_blob(0, 1690000000)))
    return con


def file_id(domain, rel):
    return hashlib.sha1(f"{domain}-{rel}".encode()).hexdigest()


def make_plain():
    d = ROOT / "plain" / UDID
    d.mkdir(parents=True)
    write_info(d, "Plain iPhone")
    plistlib.dump({"IsEncrypted": False, "Version": "10.0"}, open(d / "Manifest.plist", "wb"))
    con = new_db(d / "Manifest.db")
    for domain, rel, data, mtime in MEDIA:
        fid = file_id(domain, rel)
        (d / fid[:2]).mkdir(exist_ok=True)
        (d / fid[:2] / fid).write_bytes(data)
        con.execute("INSERT INTO Files VALUES (?,?,?,?,?)", (fid, domain, rel, 1, file_blob(len(data), mtime)))
    con.commit()
    con.close()


def make_encrypted():
    d = ROOT / "encrypted" / UDID
    d.mkdir(parents=True)
    write_info(d, "Encrypted iPhone")

    dpsl, salt = rnd(20), rnd(20)
    round1 = PBKDF2(PASSWORD, dpsl, 32, DPIC, hmac_hash_module=SHA256)
    passphrase_key = PBKDF2(round1, salt, 32, ITER, hmac_hash_module=SHA1)

    class_keys = {c: rnd(32) for c in (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11)}

    def tlv(tag, value):
        if isinstance(value, int):
            value = struct.pack(">L", value)
        return tag + struct.pack(">L", len(value)) + value

    kb = b"".join([tlv(b"VERS", 4), tlv(b"TYPE", 1), tlv(b"UUID", rnd(16)), tlv(b"HMCK", rnd(40)),
                   tlv(b"WRAP", 0), tlv(b"SALT", salt), tlv(b"ITER", ITER), tlv(b"DPWT", 1),
                   tlv(b"DPIC", DPIC), tlv(b"DPSL", dpsl)])
    for c, k in class_keys.items():
        kb += b"".join([tlv(b"UUID", rnd(16)), tlv(b"CLAS", c), tlv(b"WRAP", 2), tlv(b"KTYP", 0),
                        tlv(b"WPKY", aes_wrap(passphrase_key, k))])

    manifest_key = rnd(32)
    plistlib.dump({"IsEncrypted": True, "Version": "10.0", "BackupKeyBag": kb,
                   "ManifestKey": struct.pack("<L", 4) + aes_wrap(class_keys[4], manifest_key)},
                  open(d / "Manifest.plist", "wb"))

    tmp_db = ROOT / "tmp_manifest.db"
    con = new_db(tmp_db)
    for i, (domain, rel, data, mtime) in enumerate(MEDIA):
        fid = file_id(domain, rel)
        cls = 3 if i % 2 else 2
        key = rnd(32)
        (d / fid[:2]).mkdir(exist_ok=True)
        (d / fid[:2] / fid).write_bytes(cbc_encrypt(key, data))
        con.execute("INSERT INTO Files VALUES (?,?,?,?,?)",
                    (fid, domain, rel, 1, file_blob(len(data), mtime, cls, aes_wrap(class_keys[cls], key))))
    con.commit()
    con.close()
    (d / "Manifest.db").write_bytes(cbc_encrypt(manifest_key, tmp_db.read_bytes()))
    tmp_db.unlink()

    # Expected plaintexts, for the Rust tests to compare against.
    expected = {file_id(dm, rel): hashlib.sha256(data).hexdigest() for dm, rel, data, _ in MEDIA}
    (ROOT / "expected_sha256.json").write_text(__import__("json").dumps(expected, indent=1, sort_keys=True))


def verify_with_independent_library():
    from iphone_backup_decrypt import EncryptedBackup
    b = EncryptedBackup(backup_directory=str(ROOT / "encrypted" / UDID), passphrase=PASSWORD)
    b.test_decryption()
    out = b.extract_file_as_bytes("Media/DCIM/100APPLE/IMG_0001.JPG", domain_like="CameraRollDomain")
    assert out == MEDIA[0][2], "independent library decrypted the wrong bytes"
    try:
        EncryptedBackup(backup_directory=str(ROOT / "encrypted" / UDID), passphrase="wrong").test_decryption()
        raise AssertionError("wrong password was accepted")
    except Exception as e:
        assert type(e).__name__ == "IncorrectPassphraseError", e
    print("✅ iphone_backup_decrypt opens the encrypted fixture and rejects a wrong password")


if __name__ == "__main__":
    shutil.rmtree(ROOT, ignore_errors=True)
    ROOT.mkdir(parents=True)
    make_plain()
    make_encrypted()
    if "--no-verify" not in sys.argv:
        verify_with_independent_library()
    print(f"Fixtures written to {ROOT}")
