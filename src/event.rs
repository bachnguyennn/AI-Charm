#[derive(Debug, PartialEq, Clone, Copy)]
pub enum CharmEvent {
    ButtonPressed,
    ButtonReleased,
    ResponseReceived,
    AudioFinished,
    /// A short touch, when the finger lifts.
    Tap,
    DoubleTap,
    /// The microphone or the speaker does not work.
    AudioFailed,
    Timeout,
}
