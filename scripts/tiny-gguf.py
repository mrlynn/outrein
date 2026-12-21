#!/usr/bin/env python3
"""Writes a tiny random-weight llama GGUF (about 0.5 MB) for engine tests.

Usage: scripts/tiny-gguf.py <llama.cpp source dir> <out.gguf>
Needs numpy. The model answers with noise; it only proves the engine loads
and serves a model end to end."""
import sys, numpy as np
sys.path.insert(0, sys.argv[1] + "/gguf-py")
import gguf
out = sys.argv[2]
w = gguf.GGUFWriter(out, "llama")
n_vocab, n_embd, n_ff, n_layer, n_head = 261, 64, 128, 2, 4
w.add_name("tiny-test")
w.add_context_length(2048); w.add_embedding_length(n_embd); w.add_block_count(n_layer)
w.add_feed_forward_length(n_ff); w.add_head_count(n_head); w.add_head_count_kv(n_head)
w.add_rope_dimension_count(n_embd // n_head); w.add_layer_norm_rms_eps(1e-5)
w.add_file_type(gguf.LlamaFileType.ALL_F32)
# byte-level gpt2 vocab
bs = list(range(ord("!"), ord("~")+1))+list(range(ord("¡"), ord("¬")+1))+list(range(ord("®"), ord("ÿ")+1))
cs = bs[:]; n=0
for b in range(256):
    if b not in bs: bs.append(b); cs.append(256+n); n+=1
byte_tok = {b: chr(c) for b, c in zip(bs, cs)}
toks = [byte_tok[b] for b in range(256)] + ["ab", "<|im_start|>", "<|im_end|>", "<s>", "</s>"]
types = [1]*257 + [3,3,3,3]
w.add_tokenizer_model("gpt2"); w.add_tokenizer_pre("default")
w.add_token_list(toks); w.add_token_types(types); w.add_token_merges(["a b"])
w.add_bos_token_id(259); w.add_eos_token_id(258)
w.add_chat_template("{% for m in messages %}<|im_start|>{{ m.role }}\n{{ m.content }}<|im_end|>\n{% endfor %}{% if add_generation_prompt %}<|im_start|>assistant\n{% endif %}")
r = np.random.default_rng(0)
f = lambda *s: (r.standard_normal(s)*0.02).astype(np.float32)
w.add_tensor("token_embd.weight", f(n_vocab, n_embd))
w.add_tensor("output_norm.weight", np.ones(n_embd, np.float32))
w.add_tensor("output.weight", f(n_vocab, n_embd))
for i in range(n_layer):
    p = f"blk.{i}."
    w.add_tensor(p+"attn_norm.weight", np.ones(n_embd, np.float32))
    for t in ["attn_q", "attn_k", "attn_v", "attn_output"]:
        w.add_tensor(p+t+".weight", f(n_embd, n_embd))
    w.add_tensor(p+"ffn_norm.weight", np.ones(n_embd, np.float32))
    w.add_tensor(p+"ffn_gate.weight", f(n_ff, n_embd))
    w.add_tensor(p+"ffn_up.weight", f(n_ff, n_embd))
    w.add_tensor(p+"ffn_down.weight", f(n_embd, n_ff))
w.write_header_to_file(); w.write_kv_data_to_file(); w.write_tensors_to_file(); w.close()
print("ok", out)
