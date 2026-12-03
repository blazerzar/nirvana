use std::sync::LazyLock;

use iced::Subscription;
use iced::futures::stream;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    ClassType, DeclaredClass, class, declare_class, msg_send, msg_send_id, mutability, sel,
};
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::RecvError;

const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN_APPLICATION: u32 = u32::from_be_bytes(*b"rapp");

static REOPENS: LazyLock<broadcast::Sender<()>> = LazyLock::new(|| broadcast::channel(1).0);

declare_class!(
    struct ReopenHandler;

    unsafe impl ClassType for ReopenHandler {
        type Super = NSObject;
        type Mutability = mutability::InteriorMutable;
        const NAME: &'static str = "NirvanaReopenHandler";
    }

    impl DeclaredClass for ReopenHandler {}

    unsafe impl ReopenHandler {
        #[method(handleReopen:withReplyEvent:)]
        fn handle_reopen(&self, _event: &AnyObject, _reply: &AnyObject) {
            let _ = REOPENS.send(());
        }
    }
);

/// Handles the reopen event macOS sends when the Dock icon of the running
/// app is clicked. Must run on the main thread after the app has finished
/// launching, otherwise AppKit replaces the handler with its own.
pub(super) fn register() {
    let handler: Retained<ReopenHandler> = unsafe { msg_send_id![ReopenHandler::alloc(), init] };
    let manager: Retained<AnyObject> =
        unsafe { msg_send_id![class!(NSAppleEventManager), sharedAppleEventManager] };
    unsafe {
        let _: () = msg_send![
            &manager,
            setEventHandler: &*handler,
            andSelector: sel!(handleReopen:withReplyEvent:),
            forEventClass: CORE_EVENT_CLASS,
            andEventID: REOPEN_APPLICATION
        ];
    }
    std::mem::forget(handler);
}

/// Emits when the Dock icon of the running app is clicked.
pub(super) fn subscription() -> Subscription<()> {
    Subscription::run(|| {
        stream::unfold(REOPENS.subscribe(), |mut reopens| async move {
            match reopens.recv().await {
                Ok(()) | Err(RecvError::Lagged(_)) => Some(((), reopens)),
                Err(RecvError::Closed) => None,
            }
        })
    })
}
