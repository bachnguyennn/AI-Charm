#[derive(Debug, PartialEq, Clone, Copy)]
#[allow(dead_code)] // the desktop has no backend yet
pub enum CharmEvent {
    ButtonPressed,
    ButtonReleased,
    ResponseReceived,
    /// The reply asks for the QR code.
    QrRequested,
    /// The setup network did not start, or the networks could not be erased.
    SetupFailed,
    AudioFinished,
    /// A short touch, when the finger lifts.
    Tap,
    DoubleTap,
    /// A finger that moves quickly to the side.
    SwipeLeft,
    SwipeRight,
    /// The microphone or the speaker does not work.
    AudioFailed,
    /// There is no connection to the backend.
    Offline,
    Timeout,
}
