//! Draggable regions for the native Wayland (CEF Views) backend.
//!
//! A frameless window has nothing to grab, so the page marks its draggable areas with
//! `data-tauri-drag-region`. A small injected stylesheet turns those into
//! `-webkit-app-region: drag`, CEF reports the resulting regions through
//! `DragHandler::on_draggable_regions_changed`, and they are handed to the CEF Views
//! window with `Window::set_draggable_regions`.
//!
//! Ported from `src/native_wayland/drag.rs` of commit ddd270e.

use std::sync::{Arc, Mutex};

use cef::*;
use tauri_runtime::webview::InitializationScript;

const DRAG_REGION_SCRIPT: &str = r#"
(() => {
  addEventListener("DOMContentLoaded", () => {
    const style = document.createElement("style");
    const nonce = document.querySelector("style[nonce], script[nonce]")?.nonce;
    if (nonce) style.nonce = nonce;
    style.textContent = `
      [data-tauri-drag-region]:not([data-tauri-drag-region="false"]) {
        -webkit-app-region: drag;
      }
      [data-tauri-drag-region]:not([data-tauri-drag-region="deep"]) * {
        -webkit-app-region: no-drag;
      }
      [data-tauri-drag-region="false"],
      [data-tauri-drag-region="deep"] :is(a, button, input, select, textarea, label, summary,
        [contenteditable]:not([contenteditable="false"]), [tabindex]:not([tabindex="-1"]),
        [role="button"], [role="link"], [role="menuitem"], [role="tab"], [role="checkbox"],
        [role="radio"], [role="switch"], [role="option"]):not([data-tauri-drag-region]) {
        -webkit-app-region: no-drag;
      }
    `;
    (document.head || document.documentElement).append(style);
  }, { once: true });
})();
"#;

pub(super) fn drag_region_initialization_script() -> InitializationScript {
  InitializationScript {
    script: DRAG_REGION_SCRIPT.to_string(),
    for_main_frame_only: true,
  }
}

#[derive(Default)]
struct RegionsState {
  window: Option<Window>,
  regions: Vec<DraggableRegion>,
}

#[derive(Clone, Default)]
pub(crate) struct DraggableRegions(Arc<Mutex<RegionsState>>);

impl DraggableRegions {
  fn attach(&self, window: Window) {
    let regions = {
      let mut state = self.0.lock().unwrap();
      state.window = Some(window.clone());
      state.regions.clone()
    };
    window.set_draggable_regions((!regions.is_empty()).then_some(regions.as_slice()));
  }

  fn set(&self, regions: Option<&[DraggableRegion]>) {
    let (window, regions) = {
      let mut state = self.0.lock().unwrap();
      state.regions = regions.unwrap_or_default().to_vec();
      (state.window.clone(), state.regions.clone())
    };
    if let Some(window) = window {
      window.set_draggable_regions((!regions.is_empty()).then_some(regions.as_slice()));
    }
  }
}

// The native Wayland backend has exactly one window, and the CEF Views window and the client
// callbacks all run on the CEF UI thread, so one shared instance per thread is enough.
thread_local! {
  static SHARED: DraggableRegions = DraggableRegions::default();
}

fn shared() -> DraggableRegions {
  SHARED.with(Clone::clone)
}

/// Called once the CEF Views window exists (see `window.rs`).
pub(super) fn attach(window: Window) {
  shared().attach(window);
}

wrap_drag_handler! {
  struct TauriCefDraggableRegionsHandler {
    regions: DraggableRegions,
  }

  impl DragHandler {
    fn on_draggable_regions_changed(
      &self,
      _browser: Option<&mut Browser>,
      _frame: Option<&mut Frame>,
      regions: Option<&[DraggableRegion]>,
    ) {
      self.regions.set(regions);
    }
  }
}

/// The drag handler the browser client returns on native Wayland (see `cef_impl/client/mod.rs`).
pub(crate) fn draggable_regions_handler() -> DragHandler {
  TauriCefDraggableRegionsHandler::new(shared())
}
