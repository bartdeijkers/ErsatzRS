//! UCU-07 row 110 / ADR 0102: bind route surfaces before starting host work.
//! Upstream: `ErsatzTV/Startup.cs` and `Program.cs` listener isolation.

#[path = "listener_shutdown_io.rs"]
mod shutdown_io;

use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
};

use axum::{
    extract::{ConnectInfo, Request},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
    serve::ListenerExt,
    Router,
};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use super::state::AppState;

pub(crate) struct BoundListeners {
    pub(super) identity: Option<std::sync::Arc<super::oidc::Identity>>,
    admin: TcpListener,
    streaming: Option<TcpListener>,
    internal: TcpListener,
    pub(crate) admin_addr: SocketAddr,
    pub(crate) streaming_addr: SocketAddr,
    pub(crate) internal_addr: SocketAddr,
}

impl BoundListeners {
    /// All binds precede host work. An error drops every earlier owned socket.
    pub(crate) async fn bind(
        admin_addr: SocketAddr,
        streaming_addr: Option<SocketAddr>,
    ) -> io::Result<Self> {
        let admin = TcpListener::bind(admin_addr).await?;
        let admin_addr = admin.local_addr()?;
        let streaming = match streaming_addr {
            Some(address) if address != admin_addr => Some(TcpListener::bind(address).await?),
            _ => None,
        };
        let streaming_addr = streaming
            .as_ref()
            .map_or(Ok(admin_addr), TcpListener::local_addr)?;
        let loopback = if admin_addr.is_ipv4() {
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        } else {
            IpAddr::V6(Ipv6Addr::LOCALHOST)
        };
        let internal = TcpListener::bind(SocketAddr::new(loopback, 0)).await?;
        let internal_addr = internal.local_addr()?;
        Ok(Self {
            admin,
            identity: None,
            streaming,
            internal,
            admin_addr,
            streaming_addr,
            internal_addr,
        })
    }

    pub(crate) async fn serve(
        self,
        state: AppState,
        shutdown: CancellationToken,
    ) -> io::Result<()> {
        let admin_app = super::router::build_app(state.clone());
        let admin_app = match self.identity {
            Some(identity) => super::oidc::protect(admin_app, identity),
            None => admin_app,
        };
        let streaming_app = super::router::build_streaming_app(state.clone());
        let internal_app = super::router::build_internal_app(state);
        let streaming = async {
            if let Some(listener) = self.streaming {
                serve_one(listener, streaming_app, shutdown.clone()).await
            } else {
                Ok(())
            }
        };
        let (admin, streaming, internal) = tokio::join!(
            serve_one(self.admin, admin_app, shutdown.clone()),
            streaming,
            serve_one(self.internal, internal_app, shutdown.clone()),
        );
        admin.and(streaming).and(internal)
    }
}

/// Turn wildcard binds into a reachable local origin without trusting request headers.
pub(crate) fn local_http_addr(mut address: SocketAddr) -> SocketAddr {
    let ip = match address.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    address.set_ip(ip);
    address
}

/// Resolve a wildcard listener to the interface the OS uses to reach the LAN.
/// Connecting this datagram socket asks for a route without sending a packet.
pub(crate) fn viewer_address(address: SocketAddr) -> Option<SocketAddr> {
    if !address.ip().is_unspecified() {
        return Some(address);
    }
    let routes = if address.is_ipv4() {
        ["192.0.2.1:9", "224.0.0.1:9"]
    } else {
        ["[2001:db8::1]:9", "[ff02::1]:9"]
    };
    let probe = std::net::UdpSocket::bind(SocketAddr::new(address.ip(), 0)).ok()?;
    routes.into_iter().find_map(|route| {
        probe.connect(route).ok()?;
        Some(SocketAddr::new(
            probe.local_addr().ok()?.ip(),
            address.port(),
        ))
    })
}

async fn serve_one(
    listener: TcpListener,
    app: Router,
    shutdown: CancellationToken,
) -> io::Result<()> {
    let force = CancellationToken::new();
    // TapIo supplies Axum's generic Connected implementation, preserving the
    // real SocketAddr for existing loopback/authentication checks with our I/O.
    let listener = shutdown_io::ShutdownListener::new(listener, force.clone()).tap_io(|_| {});
    let serving = async {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(shutdown.clone().cancelled_owned())
        .await
    };
    tokio::pin!(serving);
    let grace = async {
        shutdown.cancelled().await;
        tokio::time::sleep(super::bootstrap::SHUTDOWN_DRAIN_TIMEOUT).await;
    };
    let result = tokio::select! {
        result = &mut serving => result,
        () = grace => {
            // Graceful HTTP drain alone can wait forever for an unread response.
            // Wake blocked transport I/O, drop its HTTP work through existing
            // ownership paths, and still join the server rather than detach it.
            force.cancel();
            serving.await
        }
    };
    // A server error must also stop its sibling listeners and background work.
    shutdown.cancel();
    result
}

pub(crate) async fn require_loopback(request: Request, next: Next) -> Response {
    let is_loopback = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|peer| match peer.0.ip() {
            IpAddr::V4(ip) => ip.is_loopback(),
            IpAddr::V6(ip) => ip
                .to_ipv4_mapped()
                .map_or_else(|| ip.is_loopback(), |ip| ip.is_loopback()),
        });
    if !is_loopback {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(request).await
}

#[cfg(test)]
#[path = "listeners_tests.rs"]
mod tests;
