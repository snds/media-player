| Case | ios-arbitrary-ca | ios-arbitrary-noca | ios-default-ca | ios-default-noca | ios-exception-ca | ios-exception-noca | ios-local-ca | ios-local-noca | ios-media-ca | ios-media-noca |
|---|---|---|---|---|---|---|---|---|---|---|
| avplayer-plain-http-ip | Y 155ms | Y 147ms | Y 162ms | Y 219ms | Y 150ms | Y 206ms | Y 146ms | Y 165ms | Y 158ms | Y 160ms |
| avplayer-self-signed-ip | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| avplayer-local-ca-ip | Y 30ms | n -1202 | Y 32ms | n -1202 | Y 57ms | n -1202 | Y 29ms | n -1202 | Y 50ms | n -1202 |
| avplayer-plain-http-name | Y 50ms | Y 41ms | Y 54ms | Y 41ms | Y 51ms | Y 59ms | Y 53ms | Y 45ms | Y 51ms | Y 40ms |
| avplayer-self-signed-name | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| avplayer-local-ca-name | Y 43ms | n -1202 | Y 42ms | n -1202 | Y 48ms | n -1202 | Y 42ms | n -1202 | Y 43ms | n -1202 |
| urlsession-self-signed-default | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| urlsession-local-ca-default | Y 9ms | n -1202 | Y 6ms | n -1202 | Y 9ms | n -1202 | Y 5ms | n -1202 | Y 7ms | n -1202 |
| urlsession-self-signed-pinned | Y 11ms | Y 6ms | Y 6ms | Y 6ms | Y 6ms | Y 8ms | Y 6ms | Y 7ms | Y 5ms | Y 6ms |
| urlsession-self-signed-pinned-name | Y 22ms | Y 19ms | Y 27ms | Y 14ms | Y 19ms | Y 18ms | Y 18ms | Y 17ms | Y 23ms | Y 13ms |
| urlsession-self-signed-wrong-pin | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 |
| urlsession-local-ca-pinned | Y 10ms | Y 6ms | Y 7ms | Y 6ms | Y 7ms | Y 8ms | Y 6ms | Y 6ms | Y 5ms | Y 6ms |
| urlsession-ats-control-public-http | Y 40ms | Y 38ms | n -1022 | n -1022 | n -1022 | n -1022 | n -1022 | n -1022 | n -1022 | n -1022 |
| loader-challenge-self-signed | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| loader-scheme-all-self-signed | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 | n CM-12881 |
| loader-scheme-all-wrong-pin | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 | n -999 |
| loader-scheme-redirect-self-signed | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 | n -1202 |
| loopback-proxy-self-signed | Y 49ms | Y 40ms | Y 41ms | Y 42ms | Y 41ms | Y 46ms | Y 41ms | Y 41ms | Y 40ms | Y 41ms |
| loopback-proxy-wrong-pin | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 | n -1008 |
