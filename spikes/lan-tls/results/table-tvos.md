| Case | tvos-arbitrary-ca | tvos-arbitrary-noca | tvos-default-ca | tvos-default-noca | tvos-exception-ca | tvos-exception-noca | tvos-local-ca | tvos-local-noca | tvos-media-ca | tvos-media-noca |
|---|---|---|---|---|---|---|---|---|---|---|
| avplayer-plain-http-ip | Y 165ms | Y 158ms | Y 148ms | Y 224ms | Y 151ms | Y 153ms | Y 173ms | Y 156ms | Y 172ms | Y 158ms |
| avplayer-self-signed-ip | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| avplayer-local-ca-ip | Y 34ms | n -1202 | Y 32ms | n -1202 | Y 29ms | n -1202 | Y 40ms | n -1202 | Y 40ms | n -1202 |
| avplayer-plain-http-name | Y 51ms | Y 44ms | Y 71ms | Y 46ms | Y 53ms | Y 47ms | Y 47ms | Y 46ms | Y 78ms | Y 45ms |
| avplayer-self-signed-name | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| avplayer-local-ca-name | Y 49ms | n -1202 | Y 47ms | n -1202 | Y 48ms | n -1202 | Y 44ms | n -1202 | Y 47ms | n -1202 |
| urlsession-self-signed-default | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| urlsession-local-ca-default | Y 6ms | n -1202 | Y 11ms | n -1202 | Y 6ms | n -1202 | Y 7ms | n -1202 | Y 6ms | n -1202 |
| urlsession-self-signed-pinned | Y 5ms | Y 6ms | Y 11ms | Y 6ms | Y 6ms | Y 6ms | Y 7ms | Y 5ms | Y 6ms | Y 6ms |
| urlsession-self-signed-pinned-name | Y 19ms | Y 19ms | Y 24ms | Y 20ms | Y 26ms | Y 24ms | Y 21ms | Y 18ms | Y 29ms | Y 15ms |
| urlsession-self-signed-wrong-pin | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 |
| urlsession-local-ca-pinned | Y 7ms | Y 6ms | Y 6ms | Y 6ms | Y 5ms | Y 6ms | Y 7ms | Y 6ms | Y 6ms | Y 6ms |
| urlsession-ats-control-public-http | Y 84ms | Y 41ms | n -1022 | n -1022 | n -1022 | n -1022 | n -1022 | n -1022 | n -1022 | n -1022 |
| loader-challenge-self-signed | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| loader-scheme-all-self-signed | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 |
| loader-scheme-all-wrong-pin | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 |
| loader-scheme-redirect-self-signed | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| loopback-proxy-self-signed | Y 40ms | Y 40ms | Y 45ms | Y 41ms | Y 40ms | Y 40ms | Y 43ms | Y 41ms | Y 41ms | Y 49ms |
| loopback-proxy-wrong-pin | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 |
