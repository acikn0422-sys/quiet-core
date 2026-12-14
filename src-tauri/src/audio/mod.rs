//! Device discovery, file decoding, SPSC transport and persistent playback.

pub mod decoder;
pub mod devices;
pub mod output;
pub mod test_tone;

pub mod buffer;
pub mod clock;
mod conversion;
pub mod gain;

pub mod local_file;
pub mod playback;

pub mod player_state;

pub mod queue;

pub mod coordinator;
