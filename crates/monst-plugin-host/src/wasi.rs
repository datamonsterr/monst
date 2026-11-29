use std::sync::Arc;

use tokio::{sync::Semaphore, task::spawn_blocking};
use wasmtime::{
    Config, Engine, Store, StoreLimits, StoreLimitsBuilder,
    component::{Component, Linker, ResourceTable, TypedFunc},
};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::{RegisterRequest, Registration, contract::MAX_EVENT_BYTES};

const MAX_COMPONENT_BYTES: usize = 4 * 1024 * 1024;
const FUEL_PER_CALL: u64 = 5_000_000;
const FUEL_PER_YIELD: u64 = 20_000;

/// WIT world implemented by `WASIp2` extensions.
pub const WASI_PLUGIN_WIT: &str = include_str!("../wit/plugin.wit");

/// A WebAssembly component compiled from its portable binary on registration.
///
/// The component implements [`WASI_PLUGIN_WIT`]. Its `WASIp2` context has empty
/// environment and arguments, no filesystem preopens, closed stdin, discarded
/// output and disabled network access. The host bounds compilation concurrency,
/// component size, instance resources and fuel per call.
#[derive(Clone, Debug)]
pub struct WasiComponent {
    binary: Arc<[u8]>,
}

impl WasiComponent {
    /// Provide a binary component. Its format and 4 MiB size limit are checked at registration.
    #[must_use]
    pub fn new(binary: impl Into<Arc<[u8]>>) -> Self {
        Self {
            binary: binary.into(),
        }
    }
}

pub(crate) struct ComponentInstance {
    store: Store<WasiState>,
    event: TypedFunc<(String,), ()>,
}

impl ComponentInstance {
    pub(crate) async fn start(
        config: WasiComponent,
        request: RegisterRequest,
        compilation_slots: Arc<Semaphore>,
    ) -> Result<(Self, Registration), String> {
        if config.binary.len() > MAX_COMPONENT_BYTES {
            return Err("WASI component exceeded the 4 MiB binary limit".into());
        }
        let permit = compilation_slots
            .acquire_owned()
            .await
            .map_err(|error| error.to_string())?;
        let (engine, component) = spawn_blocking(move || {
            // A running compiler cannot be interrupted. Retain its permit until it exits.
            let _permit = permit;
            let mut engine_config = Config::new();
            engine_config.consume_fuel(true).wasm_component_model(true);
            let engine = Engine::new(&engine_config).map_err(|error| format!("{error:#}"))?;
            let component = Component::from_binary(&engine, &config.binary)
                .map_err(|error| format!("invalid WASI component: {error:#}"))?;
            Ok::<_, String>((engine, component))
        })
        .await
        .map_err(|error| format!("component compiler task failed: {error}"))??;

        let mut linker = Linker::new(&engine);
        wasmtime_wasi::p2::add_to_linker_async(&mut linker)
            .map_err(|error| format!("{error:#}"))?;
        let mut store = Store::new(&engine, WasiState::new());
        store.limiter(|state| &mut state.limits);
        store
            .set_fuel(FUEL_PER_CALL)
            .map_err(|error| error.to_string())?;
        store
            .fuel_async_yield_interval(Some(FUEL_PER_YIELD))
            .map_err(|error| error.to_string())?;
        let instance = linker
            .instantiate_async(&mut store, &component)
            .await
            .map_err(|error| format!("WASI instantiation failed: {error:#}"))?;
        let register = instance
            .get_typed_func::<(String,), (String,)>(&mut store, "register")
            .map_err(|error| format!("WASI register export: {error:#}"))?;
        let event = instance
            .get_typed_func::<(String,), ()>(&mut store, "on-event")
            .map_err(|error| format!("WASI on-event export: {error:#}"))?;
        let request = serde_json::to_string(&request).map_err(|error| error.to_string())?;
        let (reply,) = register
            .call_async(&mut store, (request,))
            .await
            .map_err(|error| format!("WASI register failed: {error:#}"))?;
        if reply.len() > MAX_EVENT_BYTES {
            return Err("WASI registration exceeded the 64 KiB response limit".into());
        }
        let registration = serde_json::from_str(&reply).map_err(|error| error.to_string())?;
        Ok((Self { store, event }, registration))
    }

    pub(crate) async fn on_event(&mut self, event: &str) -> Result<(), String> {
        self.store
            .set_fuel(FUEL_PER_CALL)
            .map_err(|error| error.to_string())?;
        self.event
            .call_async(&mut self.store, (event.to_owned(),))
            .await
            .map_err(|error| format!("WASI on-event failed: {error:#}"))
    }
}

struct WasiState {
    ctx: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
}

impl WasiState {
    fn new() -> Self {
        let ctx = WasiCtx::builder()
            .allow_tcp(false)
            .allow_udp(false)
            .allow_ip_name_lookup(false)
            .max_random_size(MAX_EVENT_BYTES as u64)
            .build();
        let mut table = ResourceTable::new();
        table.set_max_capacity(256);
        let limits = StoreLimitsBuilder::new()
            .memory_size(16 * 1024 * 1024)
            .table_elements(4096)
            .instances(16)
            .memories(8)
            .tables(8)
            .build();
        Self { ctx, table, limits }
    }
}

impl WasiView for WasiState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.ctx,
            table: &mut self.table,
        }
    }
}
