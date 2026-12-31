#[derive(Debug, PartialEq, Clone, Copy)]
pub enum CharmEvent {
    ButtonPressed,
    ButtonReleased,
    ResponseReceived,
    AudioFinished,
    DoubleTap,
    Timeout,
}
