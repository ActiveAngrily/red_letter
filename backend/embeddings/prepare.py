import hashlib
import platform
import urllib.request
from pathlib import Path

REVISION = "1110a243fdf4706b3f48f1d95db1a4f5529b4d41"
BASE = f"https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/resolve/{REVISION}/"
ROOT = Path(__file__).resolve().parent
MODELS = {
    "x86_64": ("onnx/model_quint8_avx2.onnx", "b941bf19f1f1283680f449fa6a7336bb5600bdcd5f84d10ddc5cd72218a0fd21"),
    "aarch64": ("onnx/model_qint8_arm64.onnx", "4278337fd0ff3c68bfb6291042cad8ab363e1d9fbc43dcb499fe91c871902474"),
}


def download(remote, local, expected):
    target = ROOT / local
    digest = hashlib.sha256()
    with urllib.request.urlopen(BASE + remote, timeout=120) as response, target.open("wb") as output:
        while chunk := response.read(64 * 1024):
            digest.update(chunk)
            output.write(chunk)
    if digest.hexdigest() != expected:
        target.unlink()
        raise RuntimeError(f"Unexpected checksum for {remote}")


download("tokenizer.json", "tokenizer.json", "be50c3628f2bf5bb5e3a7f17b1f74611b2561a3a27eeab05e5aa30f411572037")
download(MODELS[platform.machine()][0], "model.onnx", MODELS[platform.machine()][1])
