use futures::future::BoxFuture;

use crate::error::PipeResult;

/// The longest frame either side sends or accepts, the relay's limit for one binary message.
pub const MAX_FRAME_BYTES: usize = 256 * 1024;

/// An ordered, reliable pipe of whole frames between two devices: a TCP connection on the local network (each frame
/// behind a 4-byte length) or one stay of the peer on a relay web socket (each frame one binary message). Everything
/// above it is the same code for both.
///
/// A frame is whole, not a stream: it is at most [`MAX_FRAME_BYTES`], a web socket hands a message over whole, and
/// a sealed frame is only usable once its tag has been checked over all of it. Longer messages are cut into several
/// frames by the secure channel.
///
/// Dropping a `read` or `write` that is under way may end the pipe.
pub trait BytePipe: Send + Sync {
    /// The next frame; `None` once the peer ended the pipe. Fails when the pipe broke.
    fn read(&self) -> BoxFuture<'_, PipeResult<Option<Vec<u8>>>>;

    /// Fails when the pipe is closed or broke.
    fn write(&self, frame: Vec<u8>) -> BoxFuture<'_, PipeResult<()>>;

    /// Ends the pipe: a `read` or `write` under way fails or ends. Safe from any thread, more than once.
    fn close(&self);
}
