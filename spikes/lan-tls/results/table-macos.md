| Case | macos-arbitrary | macos-default | macos-exception | macos-local | macos-media |
|---|---|---|---|---|---|
| avplayer-plain-http-ip | Y 265ms | Y 240ms | Y 220ms | Y 241ms | Y 263ms |
| avplayer-self-signed-ip | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| avplayer-local-ca-ip | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| avplayer-plain-http-name | Y 21ms | Y 42ms | Y 46ms | Y 21ms | Y 2722ms |
| avplayer-self-signed-name | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| avplayer-local-ca-name | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| urlsession-self-signed-default | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| urlsession-local-ca-default | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| urlsession-self-signed-pinned | Y 4ms | Y 5ms | Y 7ms | Y 4ms | Y 4ms |
| urlsession-self-signed-pinned-name | Y 8ms | Y 7ms | Y 12ms | Y 9ms | Y 9ms |
| urlsession-self-signed-wrong-pin | n -999 | n -999 | n -999 | n -999 | n -999 |
| urlsession-local-ca-pinned | Y 4ms | Y 4ms | Y 8ms | Y 5ms | Y 5ms |
| urlsession-ats-control-public-http | Y 71ms | n -1022 | n -1022 | n -1022 | n -1022 |
| loader-challenge-self-signed | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| loader-scheme-all-self-signed | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 |
| loader-scheme-all-wrong-pin | n -999 | n -999 | n -999 | n -999 | n -999 |
| loader-scheme-redirect-self-signed | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| loopback-proxy-self-signed | Y 43ms | Y 51ms | Y 54ms | Y 43ms | Y 48ms |
| loopback-proxy-wrong-pin | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 |
