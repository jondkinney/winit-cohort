//! Pointer gestures.
//!
//! We bind only the hold gesture (`zwp_pointer_gesture_hold_v1`), which the
//! compositor emits when one or more fingers are placed on a touchpad without
//! significant movement. Its canonical use (per the protocol) is to stop kinetic
//! scrolling — winit otherwise has no way to observe a stationary finger-rest,
//! since a rest produces no `wl_pointer.axis` event.

use std::ops::Deref;
use std::sync::Mutex;

use sctk::globals::GlobalData;
use sctk::reexports::client::globals::{BindError, GlobalList};
use sctk::reexports::client::{delegate_dispatch, Connection, Dispatch, Proxy, QueueHandle};
use sctk::reexports::protocols::wp::pointer_gestures::zv1::client::{
    zwp_pointer_gesture_hold_v1::{self, ZwpPointerGestureHoldV1},
    zwp_pointer_gestures_v1::ZwpPointerGesturesV1,
};

use crate::event::{TouchPhase, WindowEvent};
use crate::platform_impl::wayland::state::WinitState;
use crate::platform_impl::wayland::{self, DeviceId, WindowId};

/// Wrapper around the pointer-gestures manager (we use the hold gesture only).
pub struct PointerGesturesState {
    manager: ZwpPointerGesturesV1,
}

impl PointerGesturesState {
    /// Bind the pointer-gestures manager. The hold gesture requires version 3,
    /// so compositors advertising an older version simply won't bind (→ `None`),
    /// degrading gracefully to no hold detection.
    pub fn new(
        globals: &GlobalList,
        queue_handle: &QueueHandle<WinitState>,
    ) -> Result<Self, BindError> {
        let manager = globals.bind(queue_handle, 3..=3, GlobalData)?;
        Ok(Self { manager })
    }
}

impl Deref for PointerGesturesState {
    type Target = ZwpPointerGesturesV1;

    fn deref(&self) -> &Self::Target {
        &self.manager
    }
}

/// Per-hold-object data: remembers the window the in-progress hold began on, so
/// the `end` event (which carries no surface) can be routed to the same window.
#[derive(Default)]
pub struct HoldData {
    window: Mutex<Option<WindowId>>,
}

impl Dispatch<ZwpPointerGesturesV1, GlobalData, WinitState> for PointerGesturesState {
    fn event(
        _state: &mut WinitState,
        _proxy: &ZwpPointerGesturesV1,
        _event: <ZwpPointerGesturesV1 as Proxy>::Event,
        _data: &GlobalData,
        _conn: &Connection,
        _qhandle: &QueueHandle<WinitState>,
    ) {
        // The manager itself emits no events.
    }
}

impl Dispatch<ZwpPointerGestureHoldV1, HoldData, WinitState> for PointerGesturesState {
    fn event(
        state: &mut WinitState,
        _proxy: &ZwpPointerGestureHoldV1,
        event: <ZwpPointerGestureHoldV1 as Proxy>::Event,
        data: &HoldData,
        _conn: &Connection,
        _qhandle: &QueueHandle<WinitState>,
    ) {
        let device_id = crate::event::DeviceId(crate::platform_impl::DeviceId::Wayland(DeviceId));
        match event {
            zwp_pointer_gesture_hold_v1::Event::Begin { surface, .. } => {
                let window_id = wayland::make_wid(&surface);
                *data.window.lock().unwrap() = Some(window_id);
                state.events_sink.push_window_event(
                    WindowEvent::HoldGesture { device_id, phase: TouchPhase::Started },
                    window_id,
                );
            },
            zwp_pointer_gesture_hold_v1::Event::End { .. } => {
                // `end` fires on lift OR cancellation (fingers moved into a real
                // scroll); either way the hold is over. No surface is carried, so
                // route it to the window the hold began on.
                if let Some(window_id) = data.window.lock().unwrap().take() {
                    state.events_sink.push_window_event(
                        WindowEvent::HoldGesture { device_id, phase: TouchPhase::Ended },
                        window_id,
                    );
                }
            },
            _ => {},
        }
    }
}

delegate_dispatch!(WinitState: [ZwpPointerGesturesV1: GlobalData] => PointerGesturesState);
delegate_dispatch!(WinitState: [ZwpPointerGestureHoldV1: HoldData] => PointerGesturesState);
