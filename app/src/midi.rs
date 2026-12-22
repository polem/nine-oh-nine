//! MIDI IN: a virtual destination named "nine-oh-nine" plus every source present at startup. Each connection
//! parses its bytes on the CoreMIDI thread and hands timestamped events to the audio thread through its
//! own ring. `$TR909_MIDI_LOG` prints each event and how long it took to arrive, and the notes the audio
//! thread applied with the step playing.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use midir::os::unix::VirtualInput;
use midir::{Ignore, MidiInput, MidiInputConnection};
use rtrb::{Consumer, Producer, RingBuffer};
use tr909::machine::{Shared, TRACKS};
use tr909::midi::{Event, Receiver};

pub const PORT: &str = "nine-oh-nine";
pub const QUEUE: usize = 1024;
/// MIDI notes the audio thread has applied, per track.
pub static APPLIED: [AtomicU32; TRACKS.len()] = [const { AtomicU32::new(0) }; TRACKS.len()];
/// Frames of the last audio callback: MIDI events are placed one such period late.
pub static BUFFER_FRAMES: AtomicU32 = AtomicU32::new(0);

/// An event at its midir timestamp, host time in microseconds.
pub struct Timed {
    pub micros: u64,
    pub event: Event,
}

pub struct Input {
    receiver: Receiver,
    shared: Arc<Shared>,
    events: Producer<Timed>,
    log: bool,
}

/// Keep the connections alive as long as MIDI should be received.
pub fn open(shared: &Arc<Shared>) -> (Vec<MidiInputConnection<Input>>, Vec<Consumer<Timed>>) {
    let log = std::env::var_os("TR909_MIDI_LOG").is_some();
    let input = || {
        let (events, queue) = RingBuffer::new(QUEUE);
        (Input { receiver: Receiver::default(), shared: shared.clone(), events, log }, queue)
    };
    let client = || {
        let mut midi = MidiInput::new(PORT).expect("open CoreMIDI client");
        midi.ignore(Ignore::SysexAndActiveSense);
        midi
    };
    let (destination, queue) = input();
    let mut connections = vec![client().create_virtual(PORT, receive, destination).expect("create virtual MIDI destination")];
    let mut queues = vec![queue];
    let sources = client();
    for port in sources.ports() {
        let (source, queue) = input();
        match client().connect(&port, PORT, receive, source) {
            Ok(connection) => {
                connections.push(connection);
                queues.push(queue);
            }
            Err(error) => eprintln!("midi: cannot connect to {}: {error}", sources.port_name(&port).unwrap_or_default()),
        }
    }
    eprintln!("midi: destination {PORT}, {} sources", connections.len() - 1);
    if log {
        let shared = shared.clone();
        std::thread::spawn(move || log_applied(&shared));
    }
    (connections, queues)
}

fn receive(micros: u64, bytes: &[u8], input: &mut Input) {
    for &byte in bytes {
        let Some(event) = input.receiver.receive(&input.shared, byte) else { continue };
        if input.log {
            eprintln!("midi: {event:?} after {} µs", host_micros().saturating_sub(micros));
        }
        if input.events.push(Timed { micros, event }).is_err() {
            eprintln!("midi: queue full, {event:?} dropped");
        }
    }
}

fn log_applied(shared: &Shared) {
    let mut last = String::new();
    loop {
        std::thread::sleep(Duration::from_millis(5));
        let counts: Vec<String> = TRACKS.iter().zip(&APPLIED).map(|(t, n)| format!("{} {}", t.name, n.load(Ordering::Relaxed))).collect();
        let line = format!(
            "applied {}, step {}, buffer {} frames",
            counts.join(" "),
            shared.playhead() + 1,
            BUFFER_FRAMES.load(Ordering::Relaxed)
        );
        if line != last {
            eprintln!("midi: {line}");
            last = line;
        }
    }
}

/// midir stamps CoreMIDI host time, mach_absolute_time in ns / 1000; CLOCK_UPTIME_RAW is that clock.
pub fn host_micros() -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    const CLOCK_UPTIME_RAW: u32 = 8;
    unsafe { clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1000 }
}
