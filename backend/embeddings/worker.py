import json
import sys
from pathlib import Path

import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer

ROOT = Path(__file__).resolve().parent
DIMENSIONS = 384
BATCH_SIZE = 8


def encode(texts):
    tokenizer = Tokenizer.from_file(str(ROOT / "tokenizer.json"))
    tokenizer.enable_truncation(max_length=256)
    tokenizer.enable_padding()
    options = ort.SessionOptions()
    options.intra_op_num_threads = 1
    options.inter_op_num_threads = 1
    options.enable_cpu_mem_arena = False
    options.enable_mem_pattern = False
    session = ort.InferenceSession(
        str(ROOT / "model.onnx"), sess_options=options, providers=["CPUExecutionProvider"]
    )
    vectors = []
    for start in range(0, len(texts), BATCH_SIZE):
        batch = tokenizer.encode_batch(texts[start : start + BATCH_SIZE])
        mask = np.array([item.attention_mask for item in batch], dtype=np.int64)
        inputs = {
            "input_ids": np.array([item.ids for item in batch], dtype=np.int64),
            "attention_mask": mask,
            "token_type_ids": np.zeros_like(mask),
        }
        states = session.run(None, inputs)[0]
        mean = (states * mask[..., None]).sum(axis=1) / mask.sum(axis=1)[:, None]
        normalized = mean / np.linalg.norm(mean, axis=1, keepdims=True).clip(min=1e-12)
        if normalized.shape != (len(batch), DIMENSIONS) or not np.isfinite(normalized).all():
            raise ValueError("Invalid model output")
        vectors.extend(normalized.tolist())
    return {"data": [{"index": index, "embedding": vector} for index, vector in enumerate(vectors)]}


def main():
    texts = json.load(sys.stdin)
    if not isinstance(texts, list) or not 1 <= len(texts) <= 64:
        raise ValueError("Expected 1–64 texts")
    if any(not isinstance(text, str) or len(text) > 12000 for text in texts):
        raise ValueError("Invalid embedding input")
    json.dump(encode(texts), sys.stdout, allow_nan=False, separators=(",", ":"))


if __name__ == "__main__":
    main()
