#!/bin/zsh
# Makes throwaway certificates in build/certs (ignored by git). Never touches this Mac's trust settings.
set -euo pipefail
cd "$(dirname "$0")/.."
IP=${1:?lan ip}; NAME=${2:?local name}
D=build/certs; mkdir -p $D; cd $D
SAN="subjectAltName=DNS:$NAME,DNS:localhost,IP:$IP,IP:127.0.0.1"
openssl ecparam -name prime256v1 -genkey -noout -out self.key
openssl req -x509 -new -key self.key -sha256 -days 365 -subj "/CN=$NAME" -out self.pem \
  -addext "$SAN" -addext "basicConstraints=critical,CA:FALSE" -addext "extendedKeyUsage=serverAuth" -addext "keyUsage=digitalSignature"
openssl ecparam -name prime256v1 -genkey -noout -out ca.key
openssl req -x509 -new -key ca.key -sha256 -days 30 -subj "/CN=Media player spike throwaway CA" -out ca.pem \
  -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign,cRLSign"
openssl ecparam -name prime256v1 -genkey -noout -out leaf.key
openssl req -new -key leaf.key -subj "/CN=$NAME" -out leaf.csr
printf '%s\nbasicConstraints=critical,CA:FALSE\nextendedKeyUsage=serverAuth\nkeyUsage=digitalSignature\n' "$SAN" > leaf.ext
openssl x509 -req -in leaf.csr -CA ca.pem -CAkey ca.key -CAcreateserial -sha256 -days 397 -extfile leaf.ext -out leaf.pem 2>/dev/null
cat leaf.pem ca.pem > leaf-chain.pem
openssl x509 -in self.pem -outform DER | shasum -a 256 | cut -d' ' -f1 > self.sha256
openssl x509 -in leaf.pem -outform DER | shasum -a 256 | cut -d' ' -f1 > leaf.sha256
ls
