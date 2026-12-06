//! gRPC transport, the way hashicorp/go-plugin talks to plugins: the plugin
//! process is a gRPC server on a Unix socket, the host is the client. On
//! Windows (go-plugin's choice there too) it is TCP loopback, TCP_NODELAY.
//!
//! Settings (documented in the result file): max message size raised to
//! 64 MiB (default 4 MiB cannot carry a 4 MiB record plus framing); HTTP/2
//! adaptive flow-control window on both sides (as grpc-go's BDP estimation).

use std::io;
#[cfg(unix)]
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tonic::transport::server::Connected;
use tonic::transport::{Endpoint, Server, Uri};
use tonic::{Request, Response, Status, Streaming};

pub mod proto {
    include!(concat!(env!("OUT_DIR"), "/bench.Sink.rs"));
}
use proto::sink_client::SinkClient;
use proto::sink_server::{Sink, SinkServer};

#[derive(Clone, PartialEq, prost::Message)]
pub struct Record {
    #[prost(bytes = "bytes", tag = "1")]
    pub data: Bytes,
}

#[derive(Clone, Copy, PartialEq, prost::Message)]
pub struct Ack {}

const MAX_MSG: usize = 64 << 20;

fn rt(threads: usize) -> io::Result<Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(threads)
        .enable_all()
        .build()
}

#[cfg(unix)]
fn tokio_stream(fd: OwnedFd) -> io::Result<tokio::net::UnixStream> {
    let s = std::os::unix::net::UnixStream::from(fd);
    s.set_nonblocking(true)?;
    tokio::net::UnixStream::from_std(s)
}

fn tokio_tcp(s: std::net::TcpStream) -> io::Result<tokio::net::TcpStream> {
    s.set_nodelay(true)?;
    s.set_nonblocking(true)?;
    tokio::net::TcpStream::from_std(s)
}

struct Svc(mpsc::Sender<Bytes>);

#[tonic::async_trait]
impl Sink for Svc {
    async fn push(&self, req: Request<Record>) -> Result<Response<Ack>, Status> {
        let _ = self.0.send(req.into_inner().data).await;
        Ok(Response::new(Ack {}))
    }

    async fn push_stream(&self, req: Request<Streaming<Record>>) -> Result<Response<Ack>, Status> {
        let mut s = req.into_inner();
        while let Some(r) = s.message().await? {
            if self.0.send(r.data).await.is_err() {
                break;
            }
        }
        Ok(Response::new(Ack {}))
    }
}

/// Consumer side: the plugin's gRPC server. Records reach the measuring
/// thread through a small channel (moves the buffer, no copy).
pub struct GrpcServer {
    rt: Runtime,
    rx: mpsc::Receiver<Bytes>,
}

impl GrpcServer {
    #[cfg(unix)]
    pub fn start(fd: OwnedFd) -> io::Result<Self> {
        let rt = rt(1)?;
        let stream = rt.block_on(async { tokio_stream(fd) })?;
        Ok(Self::serve(rt, stream))
    }

    /// Over an accepted TCP connection.
    #[cfg_attr(unix, allow(dead_code))]
    pub fn start_tcp(s: std::net::TcpStream) -> io::Result<Self> {
        let rt = rt(1)?;
        let stream = rt.block_on(async { tokio_tcp(s) })?;
        Ok(Self::serve(rt, stream))
    }

    fn serve<S>(rt: Runtime, stream: S) -> Self
    where
        S: AsyncRead + AsyncWrite + Connected + Send + Unpin + 'static,
    {
        let (tx, rx) = mpsc::channel(4);
        let svc = SinkServer::new(Svc(tx)).max_decoding_message_size(MAX_MSG);
        rt.spawn(async move {
            let incoming = tokio_stream::once(Ok::<_, io::Error>(stream));
            let _ = Server::builder()
                .http2_adaptive_window(Some(true))
                .add_service(svc)
                .serve_with_incoming(incoming)
                .await;
        });
        Self { rt, rx }
    }

    /// Next record; `None` after 5 s of silence (producer gone).
    pub fn recv(&mut self) -> Option<Bytes> {
        let rx = &mut self.rx;
        self.rt
            .block_on(async { tokio::time::timeout(Duration::from_secs(5), rx.recv()).await })
            .ok()
            .flatten()
    }
}

type OpenStream = (
    mpsc::Sender<Record>,
    tokio::task::JoinHandle<Result<(), Status>>,
);

/// Producer side: the host's gRPC client.
pub struct GrpcClient {
    rt: Runtime,
    client: SinkClient<tonic::transport::Channel>,
    /// Client-streaming mode: the open stream and the call's task.
    stream: Option<OpenStream>,
}

impl GrpcClient {
    #[cfg(unix)]
    pub fn connect(fd: OwnedFd, streaming: bool) -> io::Result<Self> {
        let rt = rt(1)?;
        let stream = rt.block_on(async { tokio_stream(fd) })?;
        Self::over(rt, stream, streaming)
    }

    /// Over a connected TCP stream.
    #[cfg_attr(unix, allow(dead_code))]
    pub fn connect_tcp(s: std::net::TcpStream, streaming: bool) -> io::Result<Self> {
        let rt = rt(1)?;
        let stream = rt.block_on(async { tokio_tcp(s) })?;
        Self::over(rt, stream, streaming)
    }

    fn over<S>(rt: Runtime, stream: S, streaming: bool) -> io::Result<Self>
    where
        S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    {
        let slot = Arc::new(Mutex::new(Some(stream)));
        let connector = tower::service_fn(move |_: Uri| {
            let s = slot.lock().unwrap().take();
            async move {
                s.map(TokioIo::new)
                    .ok_or_else(|| io::Error::other("socket already used"))
            }
        });
        let channel = rt
            .block_on(
                Endpoint::from_static("http://plugin.local")
                    .http2_adaptive_window(true)
                    .connect_with_connector(connector),
            )
            .map_err(io::Error::other)?;
        let client = SinkClient::new(channel).max_encoding_message_size(MAX_MSG);
        let stream = streaming.then(|| {
            let (tx, rx) = mpsc::channel(4);
            let mut c = client.clone();
            let call = rt.spawn(async move {
                c.push_stream(tokio_stream::wrappers::ReceiverStream::new(rx))
                    .await
                    .map(|_| ())
            });
            (tx, call)
        });
        Ok(Self { rt, client, stream })
    }

    /// Sends one record (copied out of `buf` into the message).
    pub fn send(&mut self, buf: &[u8]) -> io::Result<()> {
        let rec = Record {
            data: Bytes::copy_from_slice(buf),
        };
        match &self.stream {
            Some((tx, _)) => tx
                .blocking_send(rec)
                .map_err(|_| io::Error::other("stream closed")),
            None => self
                .rt
                .block_on(self.client.push(rec))
                .map(|_| ())
                .map_err(io::Error::other),
        }
    }

    /// Closes the stream and waits until the server has taken everything.
    pub fn finish(&mut self) -> io::Result<()> {
        if let Some((tx, call)) = self.stream.take() {
            drop(tx);
            self.rt
                .block_on(call)
                .map_err(io::Error::other)?
                .map_err(io::Error::other)?;
        }
        Ok(())
    }
}
