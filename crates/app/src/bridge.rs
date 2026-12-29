//! The object through which the QML interface and the engine talk. Both sides send JSON.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }
    unsafe extern "C++" {
        include!("desktop.h");
        #[rust_name = "run_interface"]
        fn runInterface() -> i32;
    }
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        type Backend = super::BackendRust;

        /// Something happened, see `engine::Event`.
        #[qsignal]
        fn happened(self: Pin<&mut Backend>, json: QString);

        #[qinvokable]
        fn start(self: Pin<&mut Backend>);

        /// Sends the engine a request, see `engine::Request`.
        #[qinvokable]
        fn send(self: &Backend, json: &QString);

        /// The texts of the interface in a language, as JSON.
        #[qinvokable]
        fn texts(self: &Backend, language: &QString) -> QString;

        /// The size of the interface that fits a monitor of this height.
        #[qinvokable]
        #[cxx_name = "fittingScale"]
        fn fitting_scale(self: &Backend, height: f64) -> f64;
    }
    impl cxx_qt::Threading for Backend {}
}

use crate::engine::{self, Event, Message};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use std::sync::mpsc::Sender;

#[derive(Default)]
pub struct BackendRust {
    engine: Option<Sender<Message>>,
}

impl qobject::Backend {
    fn start(mut self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        let emit = move |event: Event| {
            let json = serde_json::to_string(&event).expect("events are plain data");
            // Fails only while the program ends
            let _ = thread.queue(move |backend| backend.happened(QString::from(&json)));
        };
        self.as_mut().rust_mut().engine = Some(engine::start(emit));
    }

    fn texts(&self, language: &QString) -> QString {
        QString::from(crate::texts::of(&language.to_string()))
    }

    fn fitting_scale(&self, height: f64) -> f64 {
        devisio_core::config::fitting_scale(height)
    }

    fn send(&self, json: &QString) {
        match (serde_json::from_str(&json.to_string()), &self.engine) {
            (Ok(request), Some(engine)) => drop(engine.send(Message::Request(request))),
            (Err(e), _) => log::error!("bad request from the interface: {e}"),
            (_, None) => log::error!("a request before the start"),
        }
    }
}
