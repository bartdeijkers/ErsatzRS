//! Public HLS is a sequence of independently readable variable-rate TS files.
//! Keep the producer files and the constant-rate wrapper input untouched.
use std::{collections::VecDeque, sync::Arc};

use mpeg2ts_reader::packet::{AdaptationFieldError, Packet};

use super::{
    clock::validated_pcr_ticks, signalling::MAX_WINDOW_PACKETS, EncodedTeletextAuthoredService,
    TeletextCarousel, TeletextPacketizer, TeletextPmtInstaller, TeletextProgramSelection,
    TeletextPsiDiscovery, TeletextPsiError, TeletextServiceDescriptor, TeletextTimestamp,
};

const MODULUS: u64 = 1 << 33;
const STEP: u64 = 1_800;
const MAX_TICKS: u64 = 90_000 * 16;
const MAX_BYTES: usize = 32 * 1024 * 1024;

struct Segment {
    first: u64,
    elapsed: u64,
    batches: Vec<Vec<[u8; 188]>>,
}

/// Per HLS producer and authorized service. Retain only recent teletext
/// packets so retries and additional viewers do not advance the carousel.
pub struct HlsTeletext {
    carousel: TeletextCarousel,
    descriptor: TeletextServiceDescriptor,
    packetizer: TeletextPacketizer,
    recent: VecDeque<Segment>,
}

impl HlsTeletext {
    /// Returns None if the configured PID or the acquisition cadence is invalid.
    #[must_use]
    pub fn new(service: Arc<EncodedTeletextAuthoredService>, pid: u16) -> Option<Self> {
        Some(Self {
            descriptor: TeletextServiceDescriptor::from_authored_service(&service),
            carousel: TeletextCarousel::new_authored_shared(service).ok()?,
            packetizer: TeletextPacketizer::new(pid).ok()?,
            recent: VecDeque::new(),
        })
    }

    /// Preserve the transport counter across a publication change in the
    /// same producer. Never carry old pages or cached segments into the new
    /// service, even when both services use the same PID and PCR.
    pub fn continue_from(&mut self, previous: Self) {
        if self.packetizer.pid() == previous.packetizer.pid() {
            self.packetizer = previous.packetizer;
        }
    }

    /// Build a complete viewer segment or leave the original media available.
    /// No source bytes are changed in place. Validate the entire source before
    /// consuming a batch or exposing an amended programme map.
    pub fn render(&mut self, input: &[u8]) -> Option<Vec<u8>> {
        if input.len() > MAX_BYTES || !input.len().is_multiple_of(188) {
            return None;
        }
        let packets = input.as_chunks::<188>().0;
        let mut discovery = TeletextPsiDiscovery::new_source_epoch_selection(
            TeletextProgramSelection::SoleProgram,
            self.packetizer.pid(),
        )
        .ok()?;
        let mut iter = packets.iter();
        loop {
            let raw = iter.next()?;
            discovery.push(raw).ok()?;
            match discovery.plan(&self.descriptor) {
                Ok(_) => break,
                Err(TeletextPsiError::Incomplete) => (),
                Err(_) => return None,
            }
        }
        let mut monitor = discovery.into_monitor(&self.descriptor).ok()?;
        for chunk in iter.as_slice().chunks(MAX_WINDOW_PACKETS) {
            monitor.inspect_window(chunk).ok()?;
        }
        monitor.finish().ok()?;
        let plan = monitor.plan();
        let samples = timeline(packets, plan.pcr_pid())?;
        let (first, elapsed) = (samples.first()?.1, samples.last()?.2);
        let mut installer = TeletextPmtInstaller::new_source_epoch(plan.clone());
        // Split only before a fresh table so a fragmented PMT stays atomic.
        let mut rest = packets;
        let mut staged = Vec::new();
        let mut output_packets = 0;
        while !rest.is_empty() {
            let mut end = rest.len().min(MAX_WINDOW_PACKETS);
            if end < rest.len() {
                while end > 0
                    && u16::from(Packet::new(&rest[end]).pid()) == plan.pmt_pid()
                    && rest[end][1] & 0x40 == 0
                {
                    end -= 1;
                }
                if end == 0 {
                    return None;
                }
            }
            let (window, tail) = rest.split_at(end);
            let edits = installer.stage_window(window).ok()?;
            output_packets += edits.passthrough_packets + edits.emitted.len();
            staged.push((packets.len() - rest.len(), edits.emitted));
            rest = tail;
        }
        let batches = self.batches(first, elapsed)?;
        output_packets += batches.iter().map(Vec::len).sum::<usize>();
        let mut output = Vec::with_capacity(output_packets * 188);
        // Keep only ordered PMT edits. Original PMT and unused null slots
        // disappear, so variable-rate output needs no copy of the input.
        let mut replacements = staged
            .iter()
            .flat_map(|(base, edits)| edits.iter().map(move |(offset, raw)| (base + offset, raw)))
            .peekable();
        let mut pos = 0;
        let mut next = 0;
        // Remultiplex as VBR. Strip stuffing and retain every A/V packet,
        // PCR and presentation timestamp, including streams without nulls.
        for (index, packet) in packets.iter().enumerate() {
            let pid = u16::from(Packet::new(packet).pid());
            if pid != 0x1fff && pid != plan.pmt_pid() {
                output.extend_from_slice(packet);
            } else if let Some((_, replacement)) = replacements.next_if(|(at, _)| *at == index) {
                output.extend_from_slice(replacement);
            }
            if let Some(&(offset, _, time)) = samples.get(pos) {
                if index == offset {
                    while next * STEP <= time {
                        let batch = batches.get(usize::try_from(next).ok()?)?;
                        output.extend_from_slice(batch.as_flattened());
                        next += 1;
                    }
                    pos += 1;
                }
            }
        }
        debug_assert_eq!(output.len(), output_packets * 188);
        Some(output)
    }

    fn batches(&mut self, first: u64, elapsed: u64) -> Option<&[Vec<[u8; 188]>]> {
        if let Some(index) = self
            .recent
            .iter()
            .position(|s| s.first == first && s.elapsed == elapsed)
        {
            return Some(&self.recent[index].batches);
        }
        let start = TeletextTimestamp::new(first).ok()?;
        let mut batches = Vec::new();
        for index in 0..=elapsed / STEP {
            let batch = self.carousel.next_batch().ok()?;
            let pts = start.wrapping_add(index * STEP + 9_000);
            batches.push(self.packetizer.packetize(&batch, pts));
        }
        if self.recent.len() == 8 {
            self.recent.pop_front();
        }
        self.recent.push_back(Segment {
            first,
            elapsed,
            batches,
        });
        Some(&self.recent.back()?.batches)
    }
}

fn timeline(packets: &[[u8; 188]], pid: u16) -> Option<Vec<(usize, u64, u64)>> {
    let mut samples = Vec::new();
    let mut previous = None;
    let mut elapsed = 0;
    for (index, raw) in packets.iter().enumerate() {
        let packet = Packet::new(raw);
        if u16::from(packet.pid()) != pid {
            continue;
        }
        let Some(field) = packet.adaptation_field() else {
            continue;
        };
        if field.discontinuity_indicator() && previous.is_some() {
            return None;
        }
        let ticks = match field.pcr() {
            Ok(clock) => validated_pcr_ticks(&packet, clock)? / 300,
            Err(AdaptationFieldError::FieldNotPresent) => continue,
            Err(_) => return None,
        };
        if let Some(last) = previous {
            let delta = (MODULUS + ticks - last) % MODULUS;
            if delta == 0 || delta > 90_000 {
                return None;
            }
            elapsed += delta;
            if elapsed > MAX_TICKS {
                return None;
            }
        }
        samples.push((index, ticks, elapsed));
        previous = Some(ticks);
    }
    (elapsed >= STEP).then_some(samples)
}
