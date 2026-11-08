//! Closing a connection from outside (SRV-287).
//!
//! A response that's cut, because its device was signed out, its session stopped or the server is
//! stopping, ends with an error from its body, and hyper then closes the connection. But hyper only looks
//! at a body when the socket has room. A player that has stopped reading fills the socket, so its cut is
//! never seen, and the connection would stay open until the player read again or went away.
//!
//! So every connection the server accepts through [`Listener`] carries a token, and each request on it
//! gets that token as a [`Closer`]. A cut response cancels it, and the connection's next read or write
//! fails at once, even one that was waiting for room: hyper drops the connection and the socket closes.
//! A whole response never closes its connection, so keep-alive is untouched. The server speaks HTTP/1.1
//! only, which has one response at a time on a connection, so closing it can't cut anything else.
//!
//! A server built some other way, as most tests are, has no [`Closer`], and a cut works as before.

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll};

use axum::extract::FromRequestParts;
use axum::extract::connect_info::Connected;
use axum::http::request::Parts;
use axum::serve::IncomingStream;
use mp_transcode::StreamStopper;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::{CancellationToken, WaitForCancellationFutureOwned};

/// Accepts connections that a cut response can close. Serve it with
/// `into_make_service_with_connect_info::<Peer>()`.
pub struct Listener {
    inner: TcpListener,
    open: OpenConnections,
}

impl Listener {
    /// Wraps a bound listener.
    pub fn new(inner: TcpListener) -> Listener {
        Listener {
            inner,
            open: OpenConnections(Arc::new(AtomicUsize::new(0))),
        }
    }

    /// How many of its connections are open now. Stays readable after the listener is handed to
    /// `axum::serve`.
    pub fn open_connections(&self) -> OpenConnections {
        self.open.clone()
    }
}

/// The number of a [`Listener`]'s connections that are open.
#[derive(Clone, Debug)]
pub struct OpenConnections(Arc<AtomicUsize>);

impl OpenConnections {
    /// How many there are now.
    pub fn count(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

impl axum::serve::Listener for Listener {
    type Io = Connection;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Connection, SocketAddr) {
        let (io, addr) = axum::serve::Listener::accept(&mut self.inner).await;
        self.open.0.fetch_add(1, Ordering::SeqCst);
        let close = CancellationToken::new();
        let connection = Connection {
            io,
            read_wait: Box::pin(close.clone().cancelled_owned()),
            write_wait: Box::pin(close.clone().cancelled_owned()),
            close,
            open: self.open.clone(),
        };
        (connection, addr)
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.inner.local_addr()
    }
}

/// One accepted connection. Once its token is cancelled, every read and write on it fails.
pub struct Connection {
    io: TcpStream,
    close: CancellationToken,
    read_wait: Pin<Box<WaitForCancellationFutureOwned>>,
    write_wait: Pin<Box<WaitForCancellationFutureOwned>>,
    open: OpenConnections,
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.open.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn closed() -> io::Error {
    io::Error::new(
        io::ErrorKind::ConnectionAborted,
        "the response was cut, so its connection was closed",
    )
}

/// What a poll of the socket comes to, given whether its connection was closed meanwhile. A poll that
/// would wait also waits on the token, so cancelling it wakes the connection.
fn unless_closed<T>(
    close: &CancellationToken,
    wait: &mut Pin<Box<WaitForCancellationFutureOwned>>,
    cx: &mut Context<'_>,
    poll: impl FnOnce(&mut Context<'_>) -> Poll<io::Result<T>>,
) -> Poll<io::Result<T>> {
    if close.is_cancelled() {
        return Poll::Ready(Err(closed()));
    }
    match poll(cx) {
        Poll::Pending => match wait.as_mut().poll(cx) {
            Poll::Ready(()) => Poll::Ready(Err(closed())),
            Poll::Pending => Poll::Pending,
        },
        ready => ready,
    }
}

impl AsyncRead for Connection {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let io = &mut this.io;
        unless_closed(&this.close, &mut this.read_wait, cx, |cx| {
            Pin::new(io).poll_read(cx, buf)
        })
    }
}

impl AsyncWrite for Connection {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let io = &mut this.io;
        unless_closed(&this.close, &mut this.write_wait, cx, |cx| {
            Pin::new(io).poll_write(cx, buf)
        })
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let io = &mut this.io;
        unless_closed(&this.close, &mut this.write_wait, cx, |cx| {
            Pin::new(io).poll_write_vectored(cx, bufs)
        })
    }

    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let io = &mut this.io;
        unless_closed(&this.close, &mut this.write_wait, cx, |cx| {
            Pin::new(io).poll_flush(cx)
        })
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_shutdown(cx)
    }
}

/// Who a connection came from, and what closes it.
#[derive(Clone, Debug)]
pub struct Peer {
    addr: SocketAddr,
    close: CancellationToken,
}

impl Peer {
    /// The socket's peer.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub(crate) fn closer(&self) -> Closer {
        Closer(Some(self.close.clone()))
    }
}

impl Connected<IncomingStream<'_, Listener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, Listener>) -> Peer {
        Peer {
            addr: *stream.remote_addr(),
            close: stream.io().close.clone(),
        }
    }
}

/// What closes the connection a request came on. Empty on a server that wasn't served through
/// [`Listener`].
#[derive(Clone, Debug, Default)]
pub(crate) struct Closer(Option<CancellationToken>);

impl Closer {
    /// Closes the connection once this response is cut short. A response that was all handed over
    /// leaves it open.
    pub(crate) fn close_when_cut(self, response: StreamStopper) {
        let Some(close) = self.0 else { return };
        tokio::spawn(async move {
            response.stopped().await;
            if !response.ended_whole() {
                close.cancel();
            }
        });
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Closer {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(parts
            .extensions
            .get::<Closer>()
            .cloned()
            .unwrap_or_default())
    }
}
