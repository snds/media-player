#!/bin/zsh
# Compiles one tiny module per WebAssembly feature, as base64, into harness/wasm-probes.js.
cd "${0:A:h}/.."; T=build/tools/bin/wasm-tools; O=harness/wasm-probes.js
typeset -A W
W[mvp]='(module (func (result i32) i32.const 1))'
W[mutable_globals]='(module (import "a" "g" (global (mut i32))))'
W[sign_ext]='(module (func (param i32) (result i32) local.get 0 i32.extend8_s))'
W[sat_float_to_int]='(module (func (param f32) (result i32) local.get 0 i32.trunc_sat_f32_s))'
W[bulk_memory]='(module (memory 1) (func (memory.copy (i32.const 0) (i32.const 0) (i32.const 0))))'
W[multi_value]='(module (func (result i32 i32) i32.const 1 i32.const 2))'
W[reference_types]='(module (table 1 externref) (func (param externref) (table.set (i32.const 0) (local.get 0))))'
W[simd]='(module (func (result v128) v128.const i32x4 0 0 0 0))'
W[threads_atomics]='(module (memory 1 1 shared) (func (result i32) (i32.atomic.load (i32.const 0))))'
W[tail_call]='(module (func $f) (func return_call $f))'
W[gc]='(module (type (struct)))'
print -n 'self.WASM_PROBES={' > $O
for k in ${(k)W}; do print -n "$k:\"$(print -r -- $W[$k] | $T parse -o build/probe.wasm - && base64 -i build/probe.wasm | tr -d '\n')\"," >> $O; done
print '};' >> $O
