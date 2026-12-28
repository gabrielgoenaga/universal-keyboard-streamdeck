use crossbeam_channel::Sender;
use nusb::transfer::RequestBuffer;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::config::DeviceSettings;
use crate::keycodes::{diff_report, parse_boot_report, usage_to_name};
use crate::logger;

#[derive(Debug, Clone)]
pub enum HidEvent {
    Status { connected: bool, detail: String },
    KeyDown { key: String },
    KeyUp { _key: String },
}

pub struct HidListenerHandle {
    stop: Arc<AtomicBool>,
}

impl HidListenerHandle {
    pub fn start(cfg: DeviceSettings, tx: Sender<HidEvent>, repaint: Sender<()>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);

        thread::Builder::new()
            .name("hid-winusb".into())
            .spawn(move || {
                run_hid_loop(cfg, tx, repaint, stop_flag);
            })
            .expect("No se pudo iniciar hilo HID");

        Self { stop }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for HidListenerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn send_status(tx: &Sender<HidEvent>, repaint: &Sender<()>, connected: bool, detail: impl Into<String>) {
    let _ = tx.send(HidEvent::Status {
        connected,
        detail: detail.into(),
    });
    let _ = repaint.send(());
}

fn run_hid_loop(
    cfg: DeviceSettings,
    tx: Sender<HidEvent>,
    repaint: Sender<()>,
    stop: Arc<AtomicBool>,
) {
    let mut last_connected: Option<bool> = None;

    while !stop.load(Ordering::Relaxed) {
        match open_and_read(&cfg, &tx, &repaint, &stop, &mut last_connected) {
            Ok(()) => break,
            Err(err) => {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                if last_connected != Some(false) {
                    logger::warn("hid", &err);
                    send_status(&tx, &repaint, false, "Buscando teclado secundario (WinUSB)…");
                    last_connected = Some(false);
                }
                thread::sleep(Duration::from_millis(1500));
            }
        }
    }
}

fn open_and_read(
    cfg: &DeviceSettings,
    tx: &Sender<HidEvent>,
    repaint: &Sender<()>,
    stop: &Arc<AtomicBool>,
    last_connected: &mut Option<bool>,
) -> Result<(), String> {
    let dev_info = nusb::list_devices()
        .map_err(|e| format!("Error enumerando USB: {e}"))?
        .find(|d| d.vendor_id() == cfg.vendor_id && d.product_id() == cfg.product_id)
        .ok_or_else(|| {
            format!(
                "No se encontró {:04X}:{:04X} en WinUSB",
                cfg.vendor_id, cfg.product_id
            )
        })?;

    let device = dev_info
        .open()
        .map_err(|e| format!("No se pudo abrir dispositivo USB (WinUSB): {e}"))?;
    let interface = device
        .claim_interface(cfg.interface)
        .map_err(|e| format!("No se pudo reclamar interfaz {}: {e}", cfg.interface))?;

    let product = dev_info
        .product_string()
        .unwrap_or(&cfg.name)
        .to_string();

    logger::info(
        "hid",
        &format!(
            "Teclado secundario abierto (WinUSB puro Rust): {product} ({:04X}:{:04X}), iface {}, ep 0x{:02X}",
            cfg.vendor_id, cfg.product_id, cfg.interface, cfg.endpoint
        ),
    );
    if *last_connected != Some(true) {
        send_status(&tx, &repaint, true, format!("{product} conectado (WinUSB)"));
        *last_connected = Some(true);
    }

    let mut prev_keys: BTreeSet<u8> = BTreeSet::new();
    let pkt_size = cfg.report_size.max(8);

    // En nusb, interrupt_in devuelve un futuro. Creamos un pequeño poll bloqueante sin tokio.
    let mut queue = interface.interrupt_in_queue(cfg.endpoint);
    queue.submit(RequestBuffer::new(pkt_size));

    while !stop.load(Ordering::Relaxed) {
        let completion = block_on_once(queue.next_complete());
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match completion.status {
            Ok(()) => {
                let data = &completion.data;
                let curr = parse_boot_report(data);
                let (down, up) = diff_report(&prev_keys, &curr);
                prev_keys = curr;
                for usage in up {
                    if let Some(name) = usage_to_name(usage) {
                        let _ = tx.send(HidEvent::KeyUp {
                            _key: name.to_string(),
                        });
                        let _ = repaint.send(());
                    }
                }
                for usage in down {
                    if let Some(name) = usage_to_name(usage) {
                        let _ = tx.send(HidEvent::KeyDown {
                            key: name.to_string(),
                        });
                        let _ = repaint.send(());
                    }
                }
                queue.submit(RequestBuffer::new(pkt_size));
            }
            Err(e) => {
                return Err(format!("Lectura USB interrumpida: {e}"));
            }
        }
    }

    Ok(())
}

/// Executor minimalista de un solo futuro para no depender de Tokio.
fn block_on_once<F: std::future::Future>(fut: F) -> F::Output {
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};

    fn clone(ptr: *const ()) -> RawWaker {
        RawWaker::new(ptr, &VTABLE)
    }
    fn wake(ptr: *const ()) {
        let th = unsafe { &*(ptr as *const thread::Thread) };
        th.unpark();
    }
    fn wake_by_ref(ptr: *const ()) {
        let th = unsafe { &*(ptr as *const thread::Thread) };
        th.unpark();
    }
    fn drop_waker(_: *const ()) {}

    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, wake, wake_by_ref, drop_waker);

    let th = thread::current();
    let waker = unsafe { Waker::from_raw(RawWaker::new(&th as *const _ as *const (), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = std::pin::pin!(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => thread::park_timeout(Duration::from_millis(50)),
        }
    }
}
