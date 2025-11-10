use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use rosc::{decoder, OscMessage, OscPacket, OscType};
use tokio::net::UdpSocket;
use tokio::sync::{broadcast, oneshot};
use tokio::task::JoinHandle;
use tracing::{debug, error, info, warn};

use super::params::{AfMode, CameraSnapshot, CameraState, OscParameterUpdate, StabilizerMode};

/// Configuration parameters for the OSC listener runtime.
#[derive(Clone, Debug)]
pub struct OscListenerConfig {
    pub address: IpAddr,
    pub port: u16,
    pub buffer_size: usize,
    pub broadcast_capacity: usize,
}

impl Default for OscListenerConfig {
    fn default() -> Self {
        Self {
            address: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 9001,
            buffer_size: 2048,
            broadcast_capacity: 32,
        }
    }
}

/// Errors returned by the OSC listener lifecycle methods.
#[derive(thiserror::Error, Debug)]
pub enum OscListenerError {
    #[error("listener already running")]
    AlreadyRunning,
    #[error("failed to bind UDP socket at {addr}: {source}")]
    Bind {
        addr: SocketAddr,
        #[source]
        source: std::io::Error,
    },
    #[error("listener task failed: {0}")]
    TaskJoin(#[from] tokio::task::JoinError),
}

/// Background OSC listener that captures VirtualLens2 parameters over UDP.
pub struct OscListener {
    config: OscListenerConfig,
    state: Arc<RwLock<CameraState>>,
    broadcaster: broadcast::Sender<CameraSnapshot>,
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
    task_handle: Mutex<Option<JoinHandle<()>>>,
    bound_addr: Arc<RwLock<Option<SocketAddr>>>,
}

impl OscListener {
    pub fn new(config: OscListenerConfig) -> Self {
        let (broadcaster, _) = broadcast::channel(config.broadcast_capacity.max(1));
        Self {
            config,
            state: Arc::new(RwLock::new(CameraState::default())),
            broadcaster,
            shutdown_tx: Mutex::new(None),
            task_handle: Mutex::new(None),
            bound_addr: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn start(&self) -> Result<(), OscListenerError> {
        {
            if self.task_handle.lock().is_some() {
                return Err(OscListenerError::AlreadyRunning);
            }
        }

        let addr = SocketAddr::new(self.config.address, self.config.port);
        let socket = UdpSocket::bind(addr)
            .await
            .map_err(|source| OscListenerError::Bind { addr, source })?;
        let actual_addr = socket
            .local_addr()
            .map_err(|source| OscListenerError::Bind { addr, source })?;
        {
            let mut guard = self.bound_addr.write();
            *guard = Some(actual_addr);
        }
        info!(addr = %actual_addr, "OSC listener ready");

        let state = Arc::clone(&self.state);
        let broadcaster = self.broadcaster.clone();
        let buffer_size = self.config.buffer_size;
        let bound_addr = Arc::clone(&self.bound_addr);
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        *self.shutdown_tx.lock() = Some(shutdown_tx);

        let handle = tokio::spawn(async move {
            if let Err(err) =
                run_listener(socket, buffer_size, state, broadcaster, shutdown_rx).await
            {
                error!(error = %err, "OSC listener terminated with error");
            }
            // Clear bound address when the socket closes.
            let mut guard = bound_addr.write();
            *guard = None;
        });

        *self.task_handle.lock() = Some(handle);
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), OscListenerError> {
        if let Some(sender) = self.shutdown_tx.lock().take() {
            let _ = sender.send(());
        }

        let handle = { self.task_handle.lock().take() };
        if let Some(handle) = handle {
            handle.await?;
        }

        Ok(())
    }

    pub fn latest_snapshot(&self) -> CameraSnapshot {
        self.state.read().snapshot()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CameraSnapshot> {
        self.broadcaster.subscribe()
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        *self.bound_addr.read()
    }

    pub fn is_running(&self) -> bool {
        self.task_handle.lock().is_some()
    }
}

async fn run_listener(
    socket: UdpSocket,
    buffer_size: usize,
    state: Arc<RwLock<CameraState>>,
    broadcaster: broadcast::Sender<CameraSnapshot>,
    mut shutdown_rx: oneshot::Receiver<()>,
) -> anyhow::Result<()> {
    let mut buf = vec![0u8; buffer_size.max(512)];

    loop {
        tokio::select! {
            biased;
            result = socket.recv_from(&mut buf) => {
                match result {
                    Ok((size, src)) => {
                        if size == 0 {
                            continue;
                        }
                        match decoder::decode_udp(&buf[..size]) {
                            Ok((_remainder, packet)) => {
                                process_packet(packet, &state, &broadcaster)
                            }
                            Err(err) => warn!(?src, error = %err, "Failed to decode OSC packet"),
                        }
                    }
                    Err(err) => {
                        warn!(error = %err, "UDP receive failed");
                        break;
                    }
                }
            }
            _ = &mut shutdown_rx => {
                debug!("shutdown signal received by OSC listener");
                break;
            }
        }
    }

    info!("OSC listener stopped");
    Ok(())
}

fn process_packet(
    packet: OscPacket,
    state: &Arc<RwLock<CameraState>>,
    broadcaster: &broadcast::Sender<CameraSnapshot>,
) {
    match packet {
        OscPacket::Message(message) => process_message(message, state, broadcaster),
        OscPacket::Bundle(bundle) => {
            for content in bundle.content {
                process_packet(content, state, broadcaster);
            }
        }
    }
}

fn process_message(
    message: OscMessage,
    state: &Arc<RwLock<CameraState>>,
    broadcaster: &broadcast::Sender<CameraSnapshot>,
) {
    if let Some(update) = map_message(&message) {
        let maybe_snapshot = {
            let mut guard = state.write();
            if guard.apply_update(update) {
                Some(guard.snapshot())
            } else {
                None
            }
        };

        if let Some(snapshot) = maybe_snapshot {
            if let Err(err) = broadcaster.send(snapshot) {
                debug!(error = %err, "No active OSC snapshot subscribers");
            }
        }
    } else {
        debug!(addr = %message.addr, "Unhandled OSC address");
    }
}

fn map_message(message: &OscMessage) -> Option<OscParameterUpdate> {
    let get_float = |index: usize| -> Option<f32> {
        message.args.get(index).and_then(|arg| match arg {
            OscType::Float(value) => Some(*value),
            OscType::Double(value) => Some(*value as f32),
            OscType::Int(value) => Some(*value as f32),
            OscType::Long(value) => Some(*value as f32),
            _ => None,
        })
    };

    let get_int = |index: usize| -> Option<i32> {
        message.args.get(index).and_then(|arg| match arg {
            OscType::Int(value) => Some(*value),
            OscType::Float(value) => Some(*value as i32),
            OscType::Double(value) => Some(*value as i32),
            OscType::Long(value) => Some(*value as i32),
            _ => None,
        })
    };

    match message.addr.as_str() {
        "/avatar/parameters/VL2_Zoom" => get_float(0).map(OscParameterUpdate::ZoomNormalized),
        "/avatar/parameters/VL2_Aperture" => {
            get_float(0).map(OscParameterUpdate::ApertureNormalized)
        }
        "/avatar/parameters/VL2_Exposure" => {
            get_float(0).map(OscParameterUpdate::ExposureNormalized)
        }
        "/avatar/parameters/VL2_Distance" => {
            get_float(0).map(OscParameterUpdate::DistanceNormalized)
        }
        "/avatar/parameters/VL2_ZoomMin" => get_float(0).map(OscParameterUpdate::ZoomMin),
        "/avatar/parameters/VL2_ZoomMax" => get_float(0).map(OscParameterUpdate::ZoomMax),
        "/avatar/parameters/VL2_ApertureMin" => get_float(0).map(OscParameterUpdate::ApertureMin),
        "/avatar/parameters/VL2_ApertureMax" => get_float(0).map(OscParameterUpdate::ApertureMax),
        "/avatar/parameters/VL2_ExposureRange" => {
            get_float(0).map(OscParameterUpdate::ExposureRange)
        }
        "/avatar/parameters/VL2_DistanceMin" => get_float(0).map(OscParameterUpdate::DistanceMin),
        "/avatar/parameters/VL2_DistanceMax" => get_float(0).map(OscParameterUpdate::DistanceMax),
        "/avatar/parameters/VL2_AFMode" => get_int(0)
            .and_then(|value| AfMode::from_osc_value(value))
            .map(OscParameterUpdate::AfMode),
        "/avatar/parameters/VL2_Stabilizer" => get_int(0)
            .and_then(|value| StabilizerMode::from_osc_value(value))
            .map(OscParameterUpdate::StabilizerMode),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosc::{encoder, OscMessage};
    use std::time::Duration;
    use tokio::net::UdpSocket;
    use tokio::time::timeout;

    #[tokio::test]
    async fn listener_captures_zoom_parameter() {
        let config = OscListenerConfig {
            address: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            buffer_size: 1024,
            broadcast_capacity: 16,
        };

        let listener = OscListener::new(config);
        listener.start().await.unwrap();
        let addr = listener.local_addr().expect("listener must bind to a port");
        let mut receiver = listener.subscribe();

        let message = OscMessage {
            addr: "/avatar/parameters/VL2_Zoom".to_string(),
            args: vec![OscType::Float(0.25)],
        };

        let packet = encoder::encode(&OscPacket::Message(message)).unwrap();
        let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        sender.send_to(&packet, addr).await.unwrap();

        let snapshot = timeout(Duration::from_secs(1), receiver.recv())
            .await
            .expect("expected snapshot")
            .unwrap();

        assert_eq!(snapshot.normalized.zoom, Some(0.25));

        listener.stop().await.unwrap();
    }

    #[test]
    fn map_message_parses_discrete_modes() {
        let af_message = OscMessage {
            addr: "/avatar/parameters/VL2_AFMode".into(),
            args: vec![OscType::Int(1)],
        };
        let stabilizer_message = OscMessage {
            addr: "/avatar/parameters/VL2_Stabilizer".into(),
            args: vec![OscType::Int(2)],
        };

        match map_message(&af_message) {
            Some(OscParameterUpdate::AfMode(mode)) => assert_eq!(mode, AfMode::Manual),
            other => panic!("unexpected mapping result: {:?}", other),
        }

        match map_message(&stabilizer_message) {
            Some(OscParameterUpdate::StabilizerMode(mode)) => {
                assert_eq!(mode, StabilizerMode::Auto)
            }
            other => panic!("unexpected mapping result: {:?}", other),
        }
    }

    #[tokio::test]
    async fn listener_ignores_unknown_addresses() {
        let config = OscListenerConfig {
            address: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
            buffer_size: 512,
            broadcast_capacity: 4,
        };

        let listener = OscListener::new(config);
        listener.start().await.unwrap();
        let addr = listener.local_addr().unwrap();

        let message = OscMessage {
            addr: "/avatar/parameters/UNKNOWN".into(),
            args: vec![OscType::Float(0.5)],
        };

        let packet = encoder::encode(&OscPacket::Message(message)).unwrap();
        let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        sender.send_to(&packet, addr).await.unwrap();

        // Expect timeout because no snapshot should be published for unknown addresses.
        let mut receiver = listener.subscribe();
        let result = timeout(Duration::from_millis(100), receiver.recv()).await;
        assert!(
            result.is_err(),
            "unexpected snapshot received for unknown address"
        );

        listener.stop().await.unwrap();
    }
}
