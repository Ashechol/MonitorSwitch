use crate::config::AppRole;
use crate::controller::SwitchController;
use crate::logger::AppLogger;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use mdns_sd::{IfKind, ServiceDaemon, ServiceEvent, ServiceInfo};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::error::Error as StdError;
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

pub fn format_bind_error(addr: SocketAddr, err: &std::io::Error) -> String {
    let raw = err.raw_os_error();
    if err.kind() == std::io::ErrorKind::AddrInUse
        || matches!(raw, Some(10048) | Some(48) | Some(98))
    {
        return format!(
            "端口 {} 已被其他程序占用（例如旧版 MonitorSwitch v0.1 或其他进程），局域网 API 服务未能启动。请关闭占用端口的程序，或在「偏好与诊断」中更改监听端口。({})",
            addr.port(),
            err
        );
    }
    if err.kind() == std::io::ErrorKind::PermissionDenied {
        return format!(
            "无权限监听端口 {}，请使用大于 1024 的端口或检查系统防火墙设置。({})",
            addr.port(),
            err
        );
    }
    format!("局域网 HTTP 服务无法监听 {}: {}", addr, err)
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
        controller.set_server_error(None);
    }

    pub async fn start_on(
        &self,
        addr: SocketAddr,
        controller: Arc<SwitchController>,
    ) -> Result<SocketAddr, String> {
        self.stop(&controller);

        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(e) => {
                let msg = format_bind_error(addr, &e);
                controller.set_server_running(false);
                controller.set_server_error(Some(msg.clone()));
                controller.notify_state_changed();
                return Err(msg);
            }
        };
        let local_addr = match listener.local_addr() {
            Ok(a) => a,
            Err(e) => {
                let msg = format!("Failed to get bound address: {}", e);
                controller.set_server_running(false);
                controller.set_server_error(Some(msg.clone()));
                controller.notify_state_changed();
                return Err(msg);
            }
        };

        let (tx, rx) = oneshot::channel::<()>();
        if let Ok(mut guard) = self.shutdown_tx.lock() {
            *guard = Some(tx);
        }
        if let Ok(mut a) = self.bound_addr.lock() {
            *a = Some(local_addr);
        }

        controller.set_server_error(None);
        controller.set_server_running(true);
        controller
            .logger()
            .info(format!("LAN HTTP server listening on http://{}", local_addr));
        controller.notify_state_changed();

        let router = build_router(controller.clone());
        let ctrl_clone = controller.clone();
        tokio::spawn(async move {
            let server = axum::serve(listener, router).with_graceful_shutdown(async {
                let _ = rx.await;
            });
            if let Err(e) = server.await {
                let msg = format!("LAN HTTP 服务异常退出: {}", e);
                ctrl_clone.logger().error(msg.clone());
                ctrl_clone.set_server_error(Some(msg));
            }
            ctrl_clone.set_server_running(false);
            ctrl_clone.notify_state_changed();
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
            controller.notify_state_changed();
            controller
                .logger()
                .info("Role is MacClient; embedded LAN HTTP server stopped.");
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredPeer {
    pub instance_name: String,
    pub host: String,
    pub ip: String,
    pub port: u16,
    pub role: String,
    pub version: String,
}

fn configure_mdns_interfaces(daemon: &ServiceDaemon) {
    let _ = daemon.disable_interface(IfKind::LoopbackV4);
    let _ = daemon.disable_interface(IfKind::LoopbackV6);

    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        let mut disabled_names = HashSet::new();
        for iface in ifaces {
            let name_virtual = iface.is_loopback() || is_virtual_interface_name(&iface.name);
            if name_virtual && disabled_names.insert(iface.name.clone()) {
                let _ = daemon.disable_interface(IfKind::Name(iface.name.clone()));
            }
            if let IpAddr::V4(v4) = iface.ip() {
                if v4.is_loopback() || v4.is_link_local() || is_benchmark_or_tun_ipv4(v4) {
                    let _ = daemon.disable_interface(IfKind::Addr(IpAddr::V4(v4)));
                }
            }
        }
    }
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
        configure_mdns_interfaces(&daemon);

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsSdLookupResult {
    pub instance_name: String,
    pub target_host: String,
    pub port: u16,
    pub txt: HashMap<String, String>,
}

pub fn unescape_dns_sd_string(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            // Check 3-digit decimal escape like \032 (space)
            if i + 3 < bytes.len()
                && bytes[i + 1].is_ascii_digit()
                && bytes[i + 2].is_ascii_digit()
                && bytes[i + 3].is_ascii_digit()
            {
                if let Ok(code) = std::str::from_utf8(&bytes[i + 1..i + 4])
                    .unwrap_or("")
                    .parse::<u16>()
                {
                    if code <= 255 {
                        out.push(code as u8);
                        i += 4;
                        continue;
                    }
                }
            }
            out.push(bytes[i + 1]);
            i += 2;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses `dns-sd -B _monitorswitch._tcp local.` output and returns unique added instance names.
pub fn parse_dns_sd_browse_instances(output: &str) -> Vec<String> {
    let mut instances = Vec::new();
    let mut seen = HashSet::new();

    for raw_line in output.lines() {
        let line = raw_line.trim_end_matches('\r');
        // Extract first 6 whitespace-delimited columns:
        // Timestamp, A/R, Flags, if, Domain, Service Type, then remainder is Instance Name.
        let mut rest = line.trim_start();
        if rest.is_empty()
            || rest.starts_with("Browsing ")
            || rest.starts_with("DATE:")
            || rest.starts_with("Timestamp")
        {
            continue;
        }

        let mut cols = [""; 6];
        let mut ok = true;
        for col in &mut cols {
            if let Some(ws_idx) = rest.find(char::is_whitespace) {
                *col = &rest[..ws_idx];
                rest = rest[ws_idx..].trim_start();
            } else {
                ok = false;
                break;
            }
        }
        if !ok {
            continue;
        }

        let action = cols[1];
        let service_type = cols[5];
        let instance_raw = rest.trim();

        if action.eq_ignore_ascii_case("Add")
            && service_type.contains("_monitorswitch._tcp")
            && !instance_raw.is_empty()
        {
            let name = unescape_dns_sd_string(instance_raw);
            if seen.insert(name.clone()) {
                instances.push(name);
            }
        }
    }

    instances
}

/// Parses a `dns-sd -L` TXT record line (e.g. ` port=18765 host=My\ Host role=windows_host version=2.0.0`).
pub fn parse_dns_sd_txt_line(line: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return map;
    }

    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut chars = trimmed.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                current.push('\\');
                current.push(next);
            }
        } else if c.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    for token in tokens {
        if let Some((k_raw, v_raw)) = token.split_once('=') {
            let key = unescape_dns_sd_string(k_raw).trim().to_lowercase();
            let val = unescape_dns_sd_string(v_raw);
            if !key.is_empty() {
                map.insert(key, val);
            }
        }
    }

    map
}

/// Parses `dns-sd -L <instance> _monitorswitch._tcp local.` output.
pub fn parse_dns_sd_lookup(output: &str, fallback_instance: &str) -> Option<DnsSdLookupResult> {
    let lines: Vec<&str> = output
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .collect();

    for (idx, line) in lines.iter().enumerate() {
        if let Some((left, right)) = line.split_once(" can be reached at ") {
            let endpoint_token = right.split_whitespace().next()?;
            let (host_raw, port_str) = endpoint_token.rsplit_once(':')?;
            let port = port_str.parse::<u16>().ok()?;
            let target_host = unescape_dns_sd_string(host_raw)
                .trim_end_matches('.')
                .to_string();
            if target_host.is_empty() || port == 0 {
                continue;
            }

            // Left side is "<timestamp>  <fullname>"
            let fullname = left
                .trim()
                .split_once(char::is_whitespace)
                .map(|(_, name)| unescape_dns_sd_string(name.trim()))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if fallback_instance.contains("._monitorswitch._tcp") {
                        fallback_instance.to_string()
                    } else {
                        format!("{}.{}", fallback_instance, MDNS_SERVICE_TYPE)
                    }
                });

            let mut txt = HashMap::new();
            if let Some(next_line) = lines.get(idx + 1) {
                let next_trimmed = next_line.trim();
                if !next_trimmed.is_empty()
                    && !next_line.contains(" can be reached at ")
                    && !next_trimmed.starts_with("DATE:")
                    && !next_trimmed.starts_with("Lookup ")
                    && !next_trimmed.starts_with("Timestamp")
                    && next_trimmed.contains('=')
                {
                    txt = parse_dns_sd_txt_line(next_line);
                }
            }

            return Some(DnsSdLookupResult {
                instance_name: fullname,
                target_host,
                port,
                txt,
            });
        }
    }

    None
}

/// Parses `dns-sd -G v4 <host>` output and returns the best LAN IPv4 address.
pub fn parse_dns_sd_ipv4(output: &str) -> Option<String> {
    let mut private_ip: Option<Ipv4Addr> = None;
    let mut fallback_ip: Option<Ipv4Addr> = None;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("DATE:")
            || line.starts_with("Timestamp")
            || line.contains("...STARTING...")
        {
            continue;
        }
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 6 {
            continue;
        }
        if !cols[1].eq_ignore_ascii_case("Add") {
            continue;
        }
        if let Ok(v4) = cols[5].parse::<Ipv4Addr>() {
            if v4.is_loopback()
                || v4.is_unspecified()
                || v4.is_link_local()
                || is_benchmark_or_tun_ipv4(v4)
            {
                continue;
            }
            if v4.is_private() {
                if private_ip.is_none() {
                    private_ip = Some(v4);
                }
            } else if fallback_ip.is_none() {
                fallback_ip = Some(v4);
            }
        }
    }

    private_ip.or(fallback_ip).map(|ip| ip.to_string())
}

/// Merges and deduplicates discovered peers by (IP + port) or (host + port), preserving priority order
/// and backfilling missing fields (IP, host, role, version) from later duplicates.
pub fn dedupe_peers(peers: Vec<DiscoveredPeer>) -> Vec<DiscoveredPeer> {
    let mut result: Vec<DiscoveredPeer> = Vec::new();

    for mut peer in peers {
        if peer.port == 0 {
            continue;
        }
        peer.host = peer.host.trim().trim_end_matches('.').to_string();
        peer.ip = peer.ip.trim().to_string();
        let host_norm = peer.host.to_lowercase();

        let match_idx = result.iter().position(|existing| {
            if existing.port != peer.port {
                return false;
            }
            let same_ip = !peer.ip.is_empty() && !existing.ip.is_empty() && existing.ip == peer.ip;
            let same_host = !host_norm.is_empty()
                && !existing.host.is_empty()
                && existing.host.to_lowercase() == host_norm;
            same_ip || same_host
        });

        if let Some(idx) = match_idx {
            let existing = &mut result[idx];
            if existing.ip.is_empty() && !peer.ip.is_empty() {
                existing.ip = peer.ip;
            }
            if existing.host.is_empty() && !peer.host.is_empty() {
                existing.host = peer.host;
            }
            if (existing.role.is_empty() || existing.role == "unknown")
                && !peer.role.is_empty()
                && peer.role != "unknown"
            {
                existing.role = peer.role;
            }
            if (existing.version.is_empty() || existing.version == "?")
                && !peer.version.is_empty()
                && peer.version != "?"
            {
                existing.version = peer.version;
            }
        } else {
            result.push(peer);
        }
    }

    result
}

#[cfg(target_os = "macos")]
fn run_process_with_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Option<(Option<std::process::ExitStatus>, String)> {
    use std::io::Read;
    use std::process::{Command, Stdio};

    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let mut stdout_pipe = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });

    let deadline = Instant::now() + timeout;
    let mut exit_status = None;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                exit_status = Some(st);
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }

    let output = reader.join().unwrap_or_default();
    Some((exit_status, output))
}

#[cfg(target_os = "macos")]
fn run_dns_sd_query(
    dns_sd_args: &[&str],
    secs: u64,
    exit_when_idle: bool,
) -> Option<String> {
    let secs_str = secs.max(1).to_string();
    let mut args: Vec<&str> = Vec::with_capacity(dns_sd_args.len() + 3);
    if exit_when_idle {
        args.push("-m");
    }
    args.push("-t");
    args.push(&secs_str);
    args.extend_from_slice(dns_sd_args);

    let hard_timeout = Duration::from_millis(secs.max(1) * 1000 + 800);
    if let Some((status, stdout)) = run_process_with_timeout("dns-sd", &args, hard_timeout) {
        let succeeded = status.map(|s| s.success()).unwrap_or(false);
        if succeeded || stdout.contains("...STARTING...") || stdout.contains(" can be reached at ") {
            return Some(stdout);
        }
    }

    // Fallback for older macOS versions where `dns-sd` does not support `-t` / `-m`:
    // allocate a PTY via `/usr/bin/script` so `dns-sd` line-buffers stdout before timeout kill.
    let mut pty_args: Vec<&str> = Vec::with_capacity(dns_sd_args.len() + 3);
    pty_args.push("-q");
    pty_args.push("/dev/null");
    pty_args.push("dns-sd");
    pty_args.extend_from_slice(dns_sd_args);
    run_process_with_timeout(
        "/usr/bin/script",
        &pty_args,
        Duration::from_millis(secs.max(1) * 1000),
    )
    .map(|(_, out)| out)
}

#[cfg(target_os = "macos")]
fn resolve_host_ipv4_macos(host: &str, port: u16) -> String {
    let host_fqdn = if host.ends_with('.') {
        host.to_string()
    } else {
        format!("{}.", host)
    };
    if let Some(out) = run_dns_sd_query(&["-G", "v4", &host_fqdn], 1, true) {
        if let Some(ip) = parse_dns_sd_ipv4(&out) {
            return ip;
        }
    }

    // Fallback to OS resolver (uses mDNSResponder via getaddrinfo)
    use std::net::ToSocketAddrs;
    let clean_host = host.trim_end_matches('.');
    if let Ok(addrs) = (clean_host, port).to_socket_addrs() {
        let mut fallback = None;
        for addr in addrs {
            if let IpAddr::V4(v4) = addr.ip() {
                if v4.is_loopback()
                    || v4.is_unspecified()
                    || v4.is_link_local()
                    || is_benchmark_or_tun_ipv4(v4)
                {
                    continue;
                }
                if v4.is_private() {
                    return v4.to_string();
                }
                if fallback.is_none() {
                    fallback = Some(v4.to_string());
                }
            }
        }
        if let Some(ip) = fallback {
            return ip;
        }
    }

    String::new()
}

#[cfg(target_os = "macos")]
fn discover_macos_bonjour(timeout_ms: u64, logger: &AppLogger) -> Vec<DiscoveredPeer> {
    let browse_secs = if timeout_ms >= 3000 { 2 } else { 1 };
    let browse_out = match run_dns_sd_query(&["-B", "_monitorswitch._tcp", "local."], browse_secs, false) {
        Some(out) => out,
        None => {
            logger.warn("macOS Bonjour browse (dns-sd -B) unavailable");
            return Vec::new();
        }
    };

    let instances = parse_dns_sd_browse_instances(&browse_out);
    if instances.is_empty() {
        return Vec::new();
    }

    let lookup_secs = if timeout_ms >= 2500 { 2 } else { 1 };
    let mut resolved = Vec::new();
    std::thread::scope(|s| {
        let handles: Vec<_> = instances
            .iter()
            .map(|inst| {
                let inst_name = inst.as_str();
                s.spawn(move || -> Option<DiscoveredPeer> {
                    let lookup_out = run_dns_sd_query(
                        &["-L", inst_name, "_monitorswitch._tcp", "local."],
                        lookup_secs,
                        true,
                    )?;
                    let info = parse_dns_sd_lookup(&lookup_out, inst_name)?;
                    let ip = resolve_host_ipv4_macos(&info.target_host, info.port);
                    let role = info
                        .txt
                        .get("role")
                        .cloned()
                        .unwrap_or_else(|| "unknown".to_string());
                    let version = info
                        .txt
                        .get("version")
                        .cloned()
                        .unwrap_or_else(|| "?".to_string());
                    Some(DiscoveredPeer {
                        instance_name: info.instance_name,
                        host: info.target_host,
                        ip,
                        port: info.port,
                        role,
                        version,
                    })
                })
            })
            .collect();

        for h in handles {
            if let Ok(Some(peer)) = h.join() {
                resolved.push(peer);
            }
        }
    });

    logger.info(format!(
        "macOS Bonjour (dns-sd) found {} peer(s)",
        resolved.len()
    ));
    resolved
}

fn discover_mdns_sd(timeout_ms: u64, logger: &AppLogger) -> Vec<DiscoveredPeer> {
    let daemon = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => {
            logger.warn(format!("mDNS browse failed to start daemon: {}", e));
            return Vec::new();
        }
    };
    configure_mdns_interfaces(&daemon);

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

    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(remaining.min(Duration::from_millis(200))) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let host = info.get_hostname().trim_end_matches('.').to_string();
                let ip = info
                    .get_addresses()
                    .iter()
                    .find_map(|addr| match addr {
                        IpAddr::V4(v4)
                            if !v4.is_loopback()
                                && !v4.is_link_local()
                                && !is_benchmark_or_tun_ipv4(*v4) =>
                        {
                            Some(v4.to_string())
                        }
                        _ => None,
                    })
                    .or_else(|| {
                        info.get_addresses()
                            .iter()
                            .find_map(|addr| match addr {
                                IpAddr::V4(v4) if !v4.is_loopback() => Some(v4.to_string()),
                                _ => None,
                            })
                    })
                    .unwrap_or_default();

                let port = info.get_port();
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
            Ok(_) => {}
            Err(_) => {}
        }
    }

    let _ = daemon.stop_browse(MDNS_SERVICE_TYPE);
    let _ = daemon.shutdown();
    peers
}

pub fn discover_lan_peers(timeout_ms: u64, logger: &AppLogger) -> Vec<DiscoveredPeer> {
    let clamped_ms = timeout_ms.clamp(1000, 5000);

    #[cfg(target_os = "macos")]
    let raw_peers = {
        let mut combined = Vec::new();
        std::thread::scope(|s| {
            let bonjour_handle = s.spawn(|| discover_macos_bonjour(clamped_ms, logger));
            let mdns_handle = s.spawn(|| discover_mdns_sd(clamped_ms.min(1800), logger));

            if let Ok(mut bonjour) = bonjour_handle.join() {
                combined.append(&mut bonjour);
            }
            if let Ok(mut fallback) = mdns_handle.join() {
                combined.append(&mut fallback);
            }
        });
        combined
    };

    #[cfg(not(target_os = "macos"))]
    let raw_peers = discover_mdns_sd(clamped_ms, logger);

    let peers = dedupe_peers(raw_peers);
    logger.info(format!("LAN discovery found {} unique peer(s)", peers.len()));
    peers
}

pub fn format_error_chain(err: &(dyn StdError + 'static)) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut current: Option<&(dyn StdError + 'static)> = Some(err);
    while let Some(e) = current {
        let msg = e.to_string();
        if !msg.is_empty() && parts.last().map(|p| p != &msg).unwrap_or(true) {
            parts.push(msg);
        }
        current = e.source();
    }
    if parts.is_empty() {
        "Unknown error".to_string()
    } else {
        parts.join(": ")
    }
}

pub fn classify_peer_network_error(host: &str, port: u16, chain: &str, is_macos: bool) -> String {
    if is_macos {
        let lower = chain.to_lowercase();
        let looks_like_local_net_denied = lower.contains("ehostunreach")
            || lower.contains("no route to host")
            || lower.contains("os error 65")
            || lower.contains("eperm")
            || lower.contains("operation not permitted")
            || lower.contains("permission denied")
            || lower.contains("os error 1)")
            || lower.contains("os error 13")
            || lower.contains("enetunreach")
            || lower.contains("network is unreachable")
            || lower.contains("os error 51");

        if looks_like_local_net_denied {
            return format!(
                "无法访问局域网主机 {}:{}（可能被 macOS 本地网络权限拦截）。请在「系统设置 → 隐私与安全性 → 本地网络」中允许 MonitorSwitch 访问本地网络后重启应用。(Allow MonitorSwitch in macOS System Settings → Privacy & Security → Local Network, then relaunch.) [{}]",
                host, port, chain
            );
        }
    }

    format!("{}:{} -> {}", host, port, chain)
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
                    let chain = format_error_chain(&e);
                    logger.warn(format!("Peer connection error ({}): {}", url, chain));
                    last_err = classify_peer_network_error(
                        &host,
                        port,
                        &chain,
                        cfg!(target_os = "macos"),
                    );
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

    #[tokio::test]
    async fn lan_server_surfaces_addr_in_use_error() {
        let blocker = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))
            .await
            .expect("bind blocker socket");
        let occupied_addr = blocker.local_addr().unwrap();

        let cfg = AppConfig::default();
        let logger = AppLogger::new(None);
        let controller = Arc::new(SwitchController::new(cfg, logger));
        let server = LanServerManager::new();

        let res = server.start_on(occupied_addr, controller.clone()).await;
        assert!(res.is_err());
        assert!(!controller.is_server_running());
        let err = controller.server_error().expect("server_error should be recorded");
        assert!(err.contains(&occupied_addr.port().to_string()));
        assert!(err.contains("占用") || err.contains("v0.1"));

        drop(blocker);
    }

    #[test]
    fn parses_dns_sd_browse_instances_with_spaces_and_hyphens() {
        let sample = "\
Browsing for _monitorswitch._tcp.local.
DATE: ---Tue 15 Dec 2026---
 1:05:54.811  ...STARTING...
Timestamp     A/R    Flags  if Domain               Service Type         Instance Name
 1:05:54.811  Add        2  16 local.               _monitorswitch._tcp. MonitorSwitch-WinPC
 1:05:54.900  Add        3   4 local.               _monitorswitch._tcp. MonitorSwitch-My Mac Studio - Desk
 1:05:55.000  Add        2  12 local.               _monitorswitch._tcp. MonitorSwitch-WinPC
 1:05:55.100  Rmv        2  16 local.               _monitorswitch._tcp. MonitorSwitch-Removed
 1:05:55.200  Add        2  16 local.               _monitorswitch._tcp. MonitorSwitch\\032Lab-PC
";
        let instances = parse_dns_sd_browse_instances(sample);
        assert_eq!(
            instances,
            vec![
                "MonitorSwitch-WinPC".to_string(),
                "MonitorSwitch-My Mac Studio - Desk".to_string(),
                "MonitorSwitch Lab-PC".to_string(),
            ]
        );
    }

    #[test]
    fn parses_dns_sd_lookup_with_txt_records_and_escaped_spaces() {
        let sample = "\
Lookup MonitorSwitch-WinPC._monitorswitch._tcp.local.
DATE: ---Tue 15 Dec 2026---
 1:06:08.484  ...STARTING...
 1:06:09.669  MonitorSwitch-WinPC._monitorswitch._tcp.local. can be reached at WinPC.local.:18765 (interface 16)
 port=18765 version=2.0.0 host=WinPC role=windows_host
";
        let res = parse_dns_sd_lookup(sample, "MonitorSwitch-WinPC").expect("lookup parsed");
        assert_eq!(
            res.instance_name,
            "MonitorSwitch-WinPC._monitorswitch._tcp.local."
        );
        assert_eq!(res.target_host, "WinPC.local");
        assert_eq!(res.port, 18765);
        assert_eq!(res.txt.get("host").map(String::as_str), Some("WinPC"));
        assert_eq!(
            res.txt.get("role").map(String::as_str),
            Some("windows_host")
        );
        assert_eq!(res.txt.get("version").map(String::as_str), Some("2.0.0"));
        assert_eq!(res.txt.get("port").map(String::as_str), Some("18765"));

        let spaced_sample = "\
Lookup MonitorSwitch\\032Office\\032PC._monitorswitch._tcp.local.
 1:06:09.669  MonitorSwitch\\032Office\\032PC._monitorswitch._tcp.local. can be reached at Office-PC.local.:19000 (interface 14)
 host=Office\\ PC role=windows_host version=2.0.1
";
        let spaced = parse_dns_sd_lookup(spaced_sample, "MonitorSwitch Office PC")
            .expect("spaced lookup parsed");
        assert_eq!(
            spaced.instance_name,
            "MonitorSwitch Office PC._monitorswitch._tcp.local."
        );
        assert_eq!(spaced.target_host, "Office-PC.local");
        assert_eq!(spaced.port, 19000);
        assert_eq!(
            spaced.txt.get("host").map(String::as_str),
            Some("Office PC")
        );
        assert_eq!(spaced.txt.get("version").map(String::as_str), Some("2.0.1"));
    }

    #[test]
    fn parses_dns_sd_ipv4_filtering_virtual_and_loopback() {
        let sample = "\
DATE: ---Tue 15 Dec 2026---
 1:06:10.499  ...STARTING...
Timestamp     A/R  Flags         IF  Hostname                               Address                                      TTL
 1:06:10.500  Add  40000002       1  WinPC.local.                           127.0.0.1                                    120
 1:06:10.500  Add  40000002      11  WinPC.local.                           198.18.0.1                                   120
 1:06:10.500  Add  40000002      12  WinPC.local.                           169.254.10.20                                120
 1:06:10.500  Add  40000002      16  WinPC.local.                           192.168.1.50                                 120
";
        assert_eq!(parse_dns_sd_ipv4(sample), Some("192.168.1.50".to_string()));
    }

    #[test]
    fn deduplicates_and_merges_peers_by_host_and_ip_port() {
        let peers = vec![
            DiscoveredPeer {
                instance_name: "MonitorSwitch-WinPC._monitorswitch._tcp.local.".to_string(),
                host: "WinPC.local.".to_string(),
                ip: "".to_string(),
                port: 18765,
                role: "windows_host".to_string(),
                version: "2.0.0".to_string(),
            },
            DiscoveredPeer {
                instance_name: "MonitorSwitch-WinPC._monitorswitch._tcp.local.".to_string(),
                host: "winpc.local".to_string(),
                ip: "192.168.1.50".to_string(),
                port: 18765,
                role: "unknown".to_string(),
                version: "?".to_string(),
            },
            DiscoveredPeer {
                instance_name: "MonitorSwitch-OtherName._monitorswitch._tcp.local.".to_string(),
                host: "other-alias.local".to_string(),
                ip: "192.168.1.50".to_string(),
                port: 18765,
                role: "windows_host".to_string(),
                version: "2.0.0".to_string(),
            },
            DiscoveredPeer {
                instance_name: "MonitorSwitch-Mac._monitorswitch._tcp.local.".to_string(),
                host: "MacBook.local".to_string(),
                ip: "192.168.1.55".to_string(),
                port: 18765,
                role: "mac_client".to_string(),
                version: "2.0.0".to_string(),
            },
        ];

        let deduped = dedupe_peers(peers);
        assert_eq!(deduped.len(), 2);
        assert_eq!(deduped[0].host, "WinPC.local");
        assert_eq!(deduped[0].ip, "192.168.1.50");
        assert_eq!(deduped[0].role, "windows_host");
        assert_eq!(deduped[0].version, "2.0.0");
        assert_eq!(deduped[1].host, "MacBook.local");
    }

    #[test]
    fn classifies_macos_local_network_errors_and_formats_chains() {
        #[derive(Debug)]
        struct InnerErr;
        impl std::fmt::Display for InnerErr {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "No route to host (os error 65)")
            }
        }
        impl StdError for InnerErr {}

        #[derive(Debug)]
        struct OuterErr(InnerErr);
        impl std::fmt::Display for OuterErr {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "error sending request for url (http://192.168.1.50:18765/status)")
            }
        }
        impl StdError for OuterErr {
            fn source(&self) -> Option<&(dyn StdError + 'static)> {
                Some(&self.0)
            }
        }

        let chain = format_error_chain(&OuterErr(InnerErr));
        assert!(chain.contains("error sending request"));
        assert!(chain.contains("No route to host (os error 65)"));

        let mac_hint = classify_peer_network_error("192.168.1.50", 18765, &chain, true);
        assert!(mac_hint.contains("本地网络"));
        assert!(mac_hint.contains("Local Network"));
        assert!(mac_hint.contains("os error 65"));

        let win_err = classify_peer_network_error("192.168.1.50", 18765, &chain, false);
        assert!(!win_err.contains("Local Network"));
        assert!(win_err.contains("192.168.1.50:18765"));

        let perm_hint = classify_peer_network_error(
            "WinPC.local",
            18765,
            "tcp connect error: Operation not permitted (os error 1)",
            true,
        );
        assert!(perm_hint.contains("Local Network"));
    }
}
