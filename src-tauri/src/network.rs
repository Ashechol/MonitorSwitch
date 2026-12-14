use crate::config::AppRole;
use crate::controller::SwitchController;
use crate::logger::AppLogger;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

pub const MDNS_SERVICE_TYPE: &str = "_monitorswitch._tcp.local.";

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.len() != b_bytes.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a_bytes.iter().zip(b_bytes.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn local_hostname() -> String {
    hostname::get()
        .ok()
        .and_then(|s| s.into_string().ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "MonitorSwitch-Host".to_string())
}

fn is_benchmark_or_tun_ipv4(v4: Ipv4Addr) -> bool {
    let o = v4.octets();
    // 198.18.0.0/15 (RFC 2544 benchmark range, commonly used by Clash/Mihomo/Surge TUN proxies)
    // and 100.64.0.0/10 (CGNAT / Tailscale virtual overlays)
    (o[0] == 198 && (o[1] == 18 || o[1] == 19)) || (o[0] == 100 && (o[1] & 0xC0) == 64)
}

fn is_virtual_interface_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with("utun")
        || lower.starts_with("tun")
        || lower.starts_with("tap")
        || lower.starts_with("wg")
        || lower.starts_with("tailscale")
        || lower.starts_with("awdl")
        || lower.starts_with("llw")
        || lower.starts_with("lo")
        || lower.starts_with("bridge")
        || lower.contains("vethernet")
        || lower.contains("wintun")
        || lower.contains("clash")
        || lower.contains("mihomo")
}

pub fn local_ipv4() -> String {
    let mut udp_fallback: Option<Ipv4Addr> = None;
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                if let IpAddr::V4(v4) = addr.ip() {
                    if !v4.is_loopback() && !v4.is_link_local() {
                        if !is_benchmark_or_tun_ipv4(v4) {
                            return v4.to_string();
                        }
                        udp_fallback = Some(v4);
                    }
                }
            }
        }
    }

    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        let mut private_non_virtual: Option<Ipv4Addr> = None;
        let mut any_non_virtual: Option<Ipv4Addr> = None;
        let mut private_any: Option<Ipv4Addr> = None;

        for iface in ifaces {
            if iface.is_loopback() {
                continue;
            }
            if let IpAddr::V4(v4) = iface.ip() {
                if v4.is_loopback() || v4.is_link_local() || is_benchmark_or_tun_ipv4(v4) {
                    continue;
                }
                let virtual_if = is_virtual_interface_name(&iface.name);
                if v4.is_private() {
                    if !virtual_if && private_non_virtual.is_none() {
                        private_non_virtual = Some(v4);
                    } else if private_any.is_none() {
                        private_any = Some(v4);
                    }
                } else if !virtual_if && any_non_virtual.is_none() {
                    any_non_virtual = Some(v4);
                }
            }
        }

        if let Some(ip) = private_non_virtual.or(any_non_virtual).or(private_any) {
            return ip.to_string();
        }
    }

    udp_fallback
        .map(|v4| v4.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

#[derive(Debug, Deserialize, Default)]
struct AuthQuery {
    token: Option<String>,
    noddc: Option<String>,
}

fn verify_auth(controller: &SwitchController, headers: &HeaderMap, query: &AuthQuery) -> bool {
    let expected = controller.get_config().token;
    if expected.trim().is_empty() {
        return true;
    }
    let provided = headers
        .get("x-auth-token")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .or_else(|| query.token.clone());

    match provided {
        Some(t) => constant_time_eq(t.trim(), expected.trim()),
        None => false,
    }
}

async fn handle_ping(
    State(ctrl): State<Arc<SwitchController>>,
    headers: HeaderMap,
    Query(q): Query<AuthQuery>,
) -> impl IntoResponse {
    let cfg = ctrl.get_config();
    let authenticated = verify_auth(&ctrl, &headers, &q);
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "app": "MonitorSwitch",
            "version": env!("CARGO_PKG_VERSION"),
            "host": local_hostname(),
            "role": cfg.role,
            "authenticated": authenticated
        })),
    )
}

async fn handle_status(
    State(ctrl): State<Arc<SwitchController>>,
    headers: HeaderMap,
    Query(q): Query<AuthQuery>,
) -> impl IntoResponse {
    if !verify_auth(&ctrl, &headers, &q) {
        ctrl.logger().warn("Unauthorized LAN request to /status");
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "ok": false, "error": "Unauthorized" })),
        );
    }
    let status = tokio::task::spawn_blocking({
        let ctrl = ctrl.clone();
        move || ctrl.local_status(true)
    })
    .await
    .unwrap_or_else(|_| ctrl.local_status(false));

    (StatusCode::OK, Json(serde_json::to_value(status).unwrap_or_default()))
}

async fn handle_monitors(
    State(ctrl): State<Arc<SwitchController>>,
    headers: HeaderMap,
    Query(q): Query<AuthQuery>,
) -> impl IntoResponse {
    if !verify_auth(&ctrl, &headers, &q) {
        ctrl.logger().warn("Unauthorized LAN request to /monitors");
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "ok": false, "error": "Unauthorized" })),
        );
    }
    let displays = tokio::task::spawn_blocking({
        let ctrl = ctrl.clone();
        move || ctrl.local_displays(false, true)
    })
    .await
    .unwrap_or_default();

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "monitors": displays
        })),
    )
}

async fn handle_to_mac(
    State(ctrl): State<Arc<SwitchController>>,
    headers: HeaderMap,
    Query(q): Query<AuthQuery>,
) -> impl IntoResponse {
    if !verify_auth(&ctrl, &headers, &q) {
        ctrl.logger().warn("Unauthorized LAN request to /to-mac");
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "ok": false, "error": "Unauthorized" })),
        );
    }
    ctrl.logger().info("LAN API: /to-mac requested");
    let res = ctrl.switch_to_mac("lan_api").await;
    (
        StatusCode::OK,
        Json(serde_json::to_value(res).unwrap_or_default()),
    )
}

async fn handle_to_win(
    State(ctrl): State<Arc<SwitchController>>,
    headers: HeaderMap,
    Query(q): Query<AuthQuery>,
) -> impl IntoResponse {
    if !verify_auth(&ctrl, &headers, &q) {
        ctrl.logger().warn("Unauthorized LAN request to /to-win");
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "ok": false, "error": "Unauthorized" })),
        );
    }
    let noddc = q
        .noddc
        .as_deref()
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    ctrl.logger()
        .info(format!("LAN API: /to-win requested (noddc={})", noddc));
    let res = ctrl.switch_to_win(!noddc, "lan_api").await;
    (
        StatusCode::OK,
        Json(serde_json::to_value(res).unwrap_or_default()),
    )
}

async fn handle_toggle(
    State(ctrl): State<Arc<SwitchController>>,
    headers: HeaderMap,
    Query(q): Query<AuthQuery>,
) -> impl IntoResponse {
    if !verify_auth(&ctrl, &headers, &q) {
        ctrl.logger().warn("Unauthorized LAN request to /toggle");
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "ok": false, "error": "Unauthorized" })),
        );
    }
    ctrl.logger().info("LAN API: /toggle requested");
    let res = ctrl.toggle("lan_api").await;
    (
        StatusCode::OK,
        Json(serde_json::to_value(res).unwrap_or_default()),
    )
}

pub fn build_router(controller: Arc<SwitchController>) -> Router {
    Router::new()
        .route("/ping", get(handle_ping))
        .route("/", get(handle_status))
        .route("/status", get(handle_status))
        .route("/monitors", get(handle_monitors))
        .route("/to-mac", get(handle_to_mac).post(handle_to_mac))
        .route("/to-win", get(handle_to_win).post(handle_to_win))
        .route("/toggle", get(handle_toggle).post(handle_toggle))
        .with_state(controller)
}

pub struct LanServerManager {
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
    bound_addr: Mutex<Option<SocketAddr>>,
}

impl LanServerManager {
    pub fn new() -> Self {
        Self {
            shutdown_tx: Mutex::new(None),
            bound_addr: Mutex::new(None),
        }
    }

    pub fn stop(&self, controller: &SwitchController) {
        if let Ok(mut guard) = self.shutdown_tx.lock() {
            if let Some(tx) = guard.take() {
                let _ = tx.send(());
            }
        }
        if let Ok(mut addr) = self.bound_addr.lock() {
            *addr = None;
        }
        controller.set_server_running(false);
    }

    pub async fn start_on(
        &self,
        addr: SocketAddr,
        controller: Arc<SwitchController>,
    ) -> Result<SocketAddr, String> {
        self.stop(&controller);

        let listener = TcpListener::bind(addr)
            .await
            .map_err(|e| format!("Failed to bind LAN HTTP server on {}: {}", addr, e))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| format!("Failed to get bound address: {}", e))?;

        let (tx, rx) = oneshot::channel::<()>();
        if let Ok(mut guard) = self.shutdown_tx.lock() {
            *guard = Some(tx);
        }
        if let Ok(mut a) = self.bound_addr.lock() {
            *a = Some(local_addr);
        }

        controller.set_server_running(true);
        controller
            .logger()
            .info(format!("LAN HTTP server listening on http://{}", local_addr));

        let router = build_router(controller.clone());
        let ctrl_clone = controller.clone();
        tokio::spawn(async move {
            let server = axum::serve(listener, router).with_graceful_shutdown(async {
                let _ = rx.await;
            });
            if let Err(e) = server.await {
                ctrl_clone
                    .logger()
                    .error(format!("LAN HTTP server exited with error: {}", e));
            }
            ctrl_clone.set_server_running(false);
        });

        Ok(local_addr)
    }

    pub async fn sync_with_config(&self, controller: Arc<SwitchController>) -> Result<(), String> {
        let cfg = controller.get_config();
        if cfg.role == AppRole::WindowsHost {
            let addr = SocketAddr::from(([0, 0, 0, 0], cfg.listen_port));
            self.start_on(addr, controller).await.map(|_| ())
        } else {
            self.stop(&controller);
            controller
                .logger()
                .info("Role is MacClient; embedded LAN HTTP server stopped.");
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredPeer {
    pub instance_name: String,
    pub host: String,
    pub ip: String,
    pub port: u16,
    pub role: String,
    pub version: String,
}

pub struct MdnsManager {
    daemon: Mutex<Option<ServiceDaemon>>,
    service_fullname: Mutex<Option<String>>,
}

impl MdnsManager {
    pub fn new() -> Self {
        Self {
            daemon: Mutex::new(None),
            service_fullname: Mutex::new(None),
        }
    }

    pub fn stop(&self) {
        if let Ok(mut d_guard) = self.daemon.lock() {
            if let Some(daemon) = d_guard.take() {
                if let Ok(mut f_guard) = self.service_fullname.lock() {
                    if let Some(fullname) = f_guard.take() {
                        let _ = daemon.unregister(&fullname);
                    }
                }
                let _ = daemon.shutdown();
            }
        }
    }

    pub fn advertise(&self, port: u16, role: AppRole, logger: &AppLogger) {
        self.stop();

        let daemon = match ServiceDaemon::new() {
            Ok(d) => d,
            Err(e) => {
                logger.warn(format!("mDNS daemon unavailable: {}", e));
                return;
            }
        };

        let host = local_hostname();
        let host_fqdn = if host.ends_with(".local.") {
            host.clone()
        } else if host.ends_with(".local") {
            format!("{}.", host)
        } else {
            format!("{}.local.", host)
        };

        let ip = local_ipv4();
        let role_str = match role {
            AppRole::WindowsHost => "windows_host",
            AppRole::MacClient => "mac_client",
        };
        let mut props = HashMap::new();
        props.insert("role".to_string(), role_str.to_string());
        props.insert("version".to_string(), env!("CARGO_PKG_VERSION").to_string());
        props.insert("host".to_string(), host.clone());
        props.insert("port".to_string(), port.to_string());

        let instance_name = format!("MonitorSwitch-{}", host);
        match ServiceInfo::new(
            MDNS_SERVICE_TYPE,
            &instance_name,
            &host_fqdn,
            ip.as_str(),
            port,
            Some(props),
        ) {
            Ok(info) => {
                let fullname = info.get_fullname().to_string();
                if let Err(e) = daemon.register(info) {
                    logger.warn(format!("mDNS register failed: {}", e));
                    let _ = daemon.shutdown();
                    return;
                }
                logger.info(format!(
                    "mDNS advertising {} ({}:{}, role={})",
                    fullname, ip, port, role_str
                ));
                if let Ok(mut f) = self.service_fullname.lock() {
                    *f = Some(fullname);
                }
                if let Ok(mut d) = self.daemon.lock() {
                    *d = Some(daemon);
                }
            }
            Err(e) => {
                logger.warn(format!("mDNS ServiceInfo build failed: {}", e));
                let _ = daemon.shutdown();
            }
        }
    }
}

pub fn discover_lan_peers(timeout_ms: u64, logger: &AppLogger) -> Vec<DiscoveredPeer> {
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            logger.warn(format!("mDNS browse failed to start daemon: {}", e));
            return Vec::new();
        }
    };

    let receiver = match daemon.browse(MDNS_SERVICE_TYPE) {
        Ok(r) => r,
        Err(e) => {
            logger.warn(format!("mDNS browse error: {}", e));
            let _ = daemon.shutdown();
            return Vec::new();
        }
    };

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(500, 5000));
    let mut peers = Vec::new();
    let mut seen = HashSet::new();

    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(remaining.min(Duration::from_millis(200))) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let host = info.get_hostname().trim_end_matches('.').to_string();
                let ip = info
                    .get_addresses()
                    .iter()
                    .find_map(|addr| match addr {
                        IpAddr::V4(v4) if !v4.is_loopback() => Some(v4.to_string()),
                        _ => None,
                    })
                    .or_else(|| {
                        info.get_addresses()
                            .iter()
                            .next()
                            .map(|a| a.to_string())
                    })
                    .unwrap_or_default();

                let port = info.get_port();
                let key = format!("{}:{}:{}", host.to_lowercase(), ip, port);
                if seen.insert(key) {
                    let role = info
                        .get_property_val_str("role")
                        .unwrap_or("unknown")
                        .to_string();
                    let version = info
                        .get_property_val_str("version")
                        .unwrap_or("?")
                        .to_string();
                    peers.push(DiscoveredPeer {
                        instance_name: info.get_fullname().to_string(),
                        host,
                        ip,
                        port,
                        role,
                        version,
                    });
                }
            }
            Ok(_) => {}
            Err(_) => {}
        }
    }

    let _ = daemon.stop_browse(MDNS_SERVICE_TYPE);
    let _ = daemon.shutdown();
    logger.info(format!("mDNS scan found {} peer(s)", peers.len()));
    peers
}

pub struct PeerClient {
    http: Client,
}

impl PeerClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(6))
            .build()
            .expect("Failed to construct reqwest client");
        Self { http }
    }

    pub async fn call_peer(
        &self,
        hosts: &[String],
        port: u16,
        token: &str,
        path: &str,
        post_method: bool,
        logger: &AppLogger,
    ) -> Result<(String, u64, serde_json::Value), String> {
        let mut last_err = String::from("No peer host or IP configured");
        let valid_hosts: Vec<String> = hosts
            .iter()
            .map(|h| h.trim().to_string())
            .filter(|h| !h.is_empty())
            .collect();

        if valid_hosts.is_empty() {
            return Err(last_err);
        }

        for host in valid_hosts {
            let formatted_host = if host.parse::<Ipv4Addr>().is_ok() || !host.contains(':') {
                host.clone()
            } else {
                format!("[{}]", host)
            };
            let url = format!("http://{}:{}{}", formatted_host, port, path);
            let started = Instant::now();
            let req = if post_method {
                self.http.post(&url)
            } else {
                self.http.get(&url)
            };
            let req = if !token.trim().is_empty() {
                req.header("X-Auth-Token", token.trim())
            } else {
                req
            };

            match req.send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let latency = started.elapsed().as_millis() as u64;
                    let text = resp.text().await.unwrap_or_default();
                    if status.is_success() {
                        let json = serde_json::from_str::<serde_json::Value>(&text)
                            .unwrap_or_else(|_| serde_json::json!({ "ok": true, "raw": text }));
                        return Ok((format!("{}:{}", host, port), latency, json));
                    } else {
                        last_err = format!("HTTP {} from {}: {}", status.as_u16(), host, text);
                        logger.warn(format!("Peer request {} failed: {}", url, last_err));
                        if status == reqwest::StatusCode::UNAUTHORIZED {
                            return Err("Token 校验失败 (HTTP 401)，请检查两端共享 Token 是否一致".to_string());
                        }
                    }
                }
                Err(e) => {
                    last_err = format!("{} -> {}", host, e);
                    logger.warn(format!("Peer connection error ({}): {}", url, e));
                }
            }
        }

        Err(last_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq("secret_123", "secret_123"));
        assert!(!constant_time_eq("secret_123", "secret_124"));
        assert!(!constant_time_eq("secret_123", "secret"));
    }

    #[test]
    fn detects_tun_and_virtual_interfaces() {
        assert!(is_benchmark_or_tun_ipv4(Ipv4Addr::new(198, 18, 0, 1)));
        assert!(is_benchmark_or_tun_ipv4(Ipv4Addr::new(198, 19, 255, 1)));
        assert!(is_benchmark_or_tun_ipv4(Ipv4Addr::new(100, 64, 0, 2)));
        assert!(!is_benchmark_or_tun_ipv4(Ipv4Addr::new(192, 168, 1, 10)));
        assert!(!is_benchmark_or_tun_ipv4(Ipv4Addr::new(10, 0, 0, 5)));
        assert!(is_virtual_interface_name("utun4"));
        assert!(!is_virtual_interface_name("en0"));
    }

    #[tokio::test]
    async fn lan_server_ping_and_auth_on_ephemeral_port() {
        let mut cfg = AppConfig::default();
        cfg.token = "unit_test_token_abc".to_string();
        let logger = AppLogger::new(None);
        let controller = Arc::new(SwitchController::new(cfg, logger));
        let server = LanServerManager::new();

        let bound = server
            .start_on(SocketAddr::from(([127, 0, 0, 1], 0)), controller.clone())
            .await
            .expect("bind ephemeral port");

        let client = Client::builder().no_proxy().build().unwrap();

        // /ping succeeds without token
        let ping_resp = client
            .get(format!("http://{}/ping", bound))
            .send()
            .await
            .unwrap();
        assert_eq!(ping_resp.status(), reqwest::StatusCode::OK);
        let ping_json: serde_json::Value = ping_resp.json().await.unwrap();
        assert_eq!(ping_json["ok"], true);
        assert_eq!(ping_json["authenticated"], false);

        // /status without token -> 401
        let unauth_resp = client
            .get(format!("http://{}/status", bound))
            .send()
            .await
            .unwrap();
        assert_eq!(unauth_resp.status(), reqwest::StatusCode::UNAUTHORIZED);

        // /status with X-Auth-Token header -> 200
        let auth_resp = client
            .get(format!("http://{}/status", bound))
            .header("X-Auth-Token", "unit_test_token_abc")
            .send()
            .await
            .unwrap();
        assert_eq!(auth_resp.status(), reqwest::StatusCode::OK);
        let status_json: serde_json::Value = auth_resp.json().await.unwrap();
        assert_eq!(status_json["ok"], true);
        assert!(status_json["displays"].is_array());

        server.stop(&controller);
    }
}
