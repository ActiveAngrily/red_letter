"""Loopback inference for the optional local edition on Apple silicon."""
import argparse
import json
import traceback
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

import numpy as np
import onnxruntime as ort
from tokenizers import Tokenizer


class Embeddings:
    def __init__(self, root):
        self.tokenizer = Tokenizer.from_file(str(root / 'tokenizer.json'))
        self.tokenizer.enable_padding()
        self.tokenizer.enable_truncation(max_length=256)
        self.session = ort.InferenceSession(str(root / 'model.onnx'), providers=['CPUExecutionProvider'])

    def encode(self, texts):
        batch = self.tokenizer.encode_batch(texts)
        mask = np.array([x.attention_mask for x in batch], dtype=np.int64)
        inputs = dict(input_ids=np.array([x.ids for x in batch], dtype=np.int64),
                      attention_mask=mask, token_type_ids=np.zeros_like(mask))
        states = self.session.run(None, inputs)[0]
        mean = (states * mask[:, :, None]).sum(axis=1) / mask.sum(axis=1, keepdims=True)
        return mean / np.maximum(np.linalg.norm(mean, axis=1, keepdims=True), 1e-12)


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        try:
            length = int(self.headers['Content-Length'])
            if not 0 < length <= 2_000_000:
                return self.send_error(413)
            body = json.loads(self.rfile.read(length))
            if self.path == '/v1/embeddings':
                vectors = embeddings.encode(body['input'])
                result = {'data': [{'index': i, 'embedding': vector.tolist()}
                                   for i, vector in enumerate(vectors)]}
            elif self.path == '/v1/chat/completions' and not embedding_only:
                from local_editorial import complete
                result = {'choices': [{'message': {'content': json.dumps(complete(root, body))}}]}
            else:
                return self.send_error(404)
            data = json.dumps(result).encode()
        except Exception:
            traceback.print_exc()
            return self.send_error(500)
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path)
    parser.add_argument("port", type=int, default=18625, nargs="?")
    parser.add_argument("--embedding-only", action="store_true")
    args = parser.parse_args()
    root = args.models.resolve()
    embedding_only = args.embedding_only
    embeddings = Embeddings(root / 'mini')
    with HTTPServer(('127.0.0.1', args.port), Handler) as server:
        print('Local models listening', flush=True)
        server.serve_forever()
