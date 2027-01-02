//! Recent exchanges for the adapter inspector. Independent of disk logging.
use super::*;
use serde::Serialize;
use std::collections::VecDeque;

#[derive(Default, Serialize)]
pub struct Activity {
    // Cumulative counters for the scan log. No payloads or timing history.
    #[serde(skip)]
    pub requests: u64,
    #[serde(skip)]
    pub mode_01: u64,
    #[serde(skip)]
    pub uds_f4: u64,
    #[serde(skip)]
    pub negative: u64,
    #[serde(skip)]
    pub pending_timeouts: u64,
    #[serde(skip)]
    pub no_data_time: Duration,
    pub exchanges: VecDeque<(String, String)>,
    pub frames: u64,
    pub buffer_full: u64,
    pub unknown: u64,
    pub no_data: u64,
    pub timeouts: u64,
    pub receive: u64,
    pub can: u64,
}

impl Activity {
    pub(super) fn record(&mut self, line: &str, reply: &str) {
        self.timeouts += u64::from(!reply.trim_end().ends_with('>'));
        for text in reply_lines(reply, line) {
            match text {
                "BUFFER FULL" => self.buffer_full += 1,
                "?" => self.unknown += 1,
                "NO DATA" => self.no_data += 1,
                "RX ERROR" | "RX ERROR:" => self.receive += 1,
                "CAN ERROR" => self.can += 1,
                "FRAME ERROR" => self.frames += 1,
                _ => {}
            }
        }
        if self.exchanges.len() == 100 {
            self.exchanges.pop_front();
        }
        self.exchanges.push_back((
            line.chars().take(256).collect(),
            reply.chars().take(1024).collect(),
        ));
    }
}

/// Only status queries can be typed in the inspector. One normalized adapter
/// command, never a second line, diagnostic payload or change of framing.
pub fn status_query(line: &str) -> Option<String> {
    let query = line.replace(' ', "").to_ascii_uppercase();
    matches!(
        query.as_str(),
        command::READ_FIRMWARE_ID
            | command::READ_ADAPTER_DESCRIPTION
            | command::READ_ADAPTER_IDENTIFIER
            | command::DESCRIBE_PROTOCOL
            | command::READ_PROTOCOL_NUMBER
            | command::READ_SUPPLY_VOLTAGE
            | command::DUMP_RECEIVE_BUFFER
            | command::READ_CAN_STATUS
            | command::READ_ACTIVITY_MONITOR_COUNT
            | command::READ_STN_FIRMWARE_ID
            | command::READ_STN_HARDWARE_ID
    )
    .then_some(query)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_the_trace_without_forgetting_errors() {
        let mut a = Activity::default();
        a.record("ATI", "ATI\r?\r>");
        a.record("01", "NO DATA\rCAN ERROR\rRX ERROR\rBUFFER FULL\r");
        for _ in 0..101 {
            a.record("ATI", "ELM327\r>");
        }
        assert_eq!(a.exchanges.len(), 100);
        assert_eq!(
            (
                a.unknown,
                a.no_data,
                a.can,
                a.receive,
                a.buffer_full,
                a.timeouts
            ),
            (1, 1, 1, 1, 1, 1)
        );
    }

    #[test]
    fn only_accepts_single_adapter_status_queries() {
        assert_eq!(status_query("at rv").as_deref(), Some("ATRV"));
        for line in ["", "AT RV\r04", "AT SH 745", "STPX D:04", "AT MA", "AT CRA"] {
            assert_eq!(status_query(line), None);
        }
    }
}
