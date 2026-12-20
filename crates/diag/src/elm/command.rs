//! Adapter commands as sent on the wire. Prefixes for commands with arguments
//! leave the argument formatting to the caller.
//!
//! References
//! - [ELM327 datasheet](https://www.elmelectronics.com/wp-content/uploads/2016/07/ELM327DSH.pdf)
//! - [OBDLink reference manual](https://www.scantool.net/scantool/downloads/98/stn11xx21xx_frpm-c.pdf)

// Adapter lifecycle and read-only commands.
pub(super) const RESET_ADAPTER: &str = "ATZ";
pub(super) const WARM_START: &str = "AT WS";
pub(super) const READ_FIRMWARE_ID: &str = "ATI";
pub(super) const READ_ADAPTER_DESCRIPTION: &str = "AT@1";
pub(super) const READ_ADAPTER_IDENTIFIER: &str = "AT@2";
pub(super) const CLOSE_PROTOCOL: &str = "ATPC";
pub(super) const DESCRIBE_PROTOCOL: &str = "ATDP";
pub(super) const READ_PROTOCOL_NUMBER: &str = "ATDPN";
pub(super) const READ_SUPPLY_VOLTAGE: &str = "ATRV";
pub(super) const DUMP_RECEIVE_BUFFER: &str = "ATBD";
pub(super) const READ_CAN_STATUS: &str = "ATCS";
pub(super) const READ_ACTIVITY_MONITOR_COUNT: &str = "ATAMC";
pub(super) const READ_STN_FIRMWARE_ID: &str = "STI";
pub(super) const READ_STN_HARDWARE_ID: &str = "STDI";

// Formatting, timing and monitoring.
pub(super) const ECHO_ON: &str = "AT E1";
pub(super) const SPACES_OFF: &str = "AT S0";
pub(super) const SPACES_ON: &str = "AT S1";
pub(super) const LINEFEEDS_OFF: &str = "AT L0";
pub(super) const LINEFEEDS_ON: &str = "AT L1";
pub(super) const HEADERS_OFF: &str = "AT H0";
pub(super) const DISPLAY_CAN_DLC_OFF: &str = "AT D0";
pub(super) const DISPLAY_CAN_DLC_ON: &str = "AT D1";
pub(super) const ALLOW_LONG_MESSAGES: &str = "AT AL";
pub(super) const RESPONSES_OFF: &str = "AT R0";
pub(super) const RESPONSES_ON: &str = "AT R1";
pub(super) const ADAPTIVE_TIMING_OFF: &str = "AT AT 0";
pub(super) const ADAPTIVE_TIMING_AUTO: &str = "AT AT 1";
/// Sets the vehicle reply timeout to 128 ms for discovery (0x20 in 4 ms units).
pub(super) const PROBE_REPLY_TIMEOUT: &str = "AT ST 20";
/// Sets the maximum vehicle reply wait to 1020 ms (0xFF in 4 ms units).
pub(super) const NORMAL_REPLY_TIMEOUT: &str = "AT ST FF";
pub(super) const MONITOR_ALL: &str = "AT MA";

// CAN configuration and flow control.
pub(super) const CAN_FORMATTING_OFF: &str = "AT CAF0";
pub(super) const CAN_FORMATTING_ON: &str = "AT CAF1";
pub(super) const AUTO_FLOW_CONTROL_OFF: &str = "AT CFC0";
pub(super) const AUTO_FLOW_CONTROL_ON: &str = "AT CFC1";
pub(super) const SET_CAN_PRIORITY: &str = "AT CP";
pub(super) const SET_HEADER: &str = "AT SH";
pub(super) const SET_CAN_RECEIVE_ADDRESS: &str = "AT CRA";
pub(super) const SET_FLOW_CONTROL_HEADER: &str = "AT FC SH";
/// ISO-TP Continue To Send with no block limit and no minimum frame spacing.
pub(super) const FLOW_CONTROL_CONTINUE_WITHOUT_LIMITS: &str = "AT FC SD 30 00 00";
/// Mode 1 uses both custom values set by the preceding flow-control commands.
pub(super) const USE_CUSTOM_FLOW_CONTROL_HEADER_AND_DATA: &str = "AT FC SM 1";
pub(super) const CAN_500_KBIT_11_BIT: &str = "AT SP 6";
pub(super) const CAN_500_KBIT_29_BIT: &str = "AT SP 7";
pub(super) const CAN_250_KBIT_11_BIT: &str = "AT SP 8";
pub(super) const CAN_250_KBIT_29_BIT: &str = "AT SP 9";
pub(super) const STN_CAN_RX_REASSEMBLY_ON: &str = "STCSEGR 1";
pub(super) const STN_CAN_TX_SEGMENTATION_ON: &str = "STCSEGT 1";
pub(super) const STN_ADD_FLOW_CONTROL_ADDRESS_PAIR: &str = "STCFCPA";

// K-line configuration and initialization.
pub(super) const SET_WAKEUP_MESSAGE: &str = "AT WM";
/// 0x96 wakeup ticks of about 20 ms each.
pub(super) const WAKEUP_INTERVAL_3_SECONDS: &str = "AT SW 96";
pub(super) const ISO_BAUD_10400: &str = "AT IB10";
pub(super) const ISO_9141_2: &str = "AT SP 3";
pub(super) const ISO_14230_SLOW_INIT: &str = "AT SP 4";
pub(super) const ISO_14230_FAST_INIT: &str = "AT SP 5";
pub(super) const KEYWORD_CHECK_OFF: &str = "AT KW0";
pub(super) const SET_SLOW_INIT_ADDRESS: &str = "AT IIA";
pub(super) const START_SLOW_INIT: &str = "AT SI";
pub(super) const START_FAST_INIT: &str = "AT FI";
