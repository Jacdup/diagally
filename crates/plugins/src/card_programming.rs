//! Megane/Scenic II key card programming (ddt4all `plugins/card_programming.py`):
//! reads the UCH's ISK, works out the after-sales PIN from it, then learns
//! cards. ddt4all marks it untested.

use std::collections::BTreeMap;

use crate::view::{Action, Field, Kind, Level, Status, View};
use crate::{Ecu, Error, Info, Plugin, Use};

pub const INFO: Info = Info {
    id: "megane2-cards",
    name: "Megane/Scenic II card programming",
    group: "Keys",
    ecu: "UCH_84_J84_03_60",
    make,
};

const SESSION: &str = "Start Diagnostic Session";
/// Holds the ISK, which no data describes.
const RESERVED: &str = "Trame AB: Trame réservée";
const AFTER_SALES: &str = "ACCEDER AU MODE APRES-VENTE";
const PIN_DATA: &str = "Code APV";
const LEARN: &str = "APPRENDRE BADGE";
const VALIDATE: &str = "SORTIE DU MODE APV : VALIDATION";
const CANCEL: &str = "SORTIE DU MODE APV : ABANDON";
const BITS: &str = "Status général des opérations badges Bits";
const PIN_OK: &str = "VSC Code APV_Reconnu";
const LEARNING_CARDS: &str = "VSC ModeAPV_ReaffArmé";
const LEARNING_UCH: &str = "VSC ModeAPV_AppUCH_Armé";
const BYTES: &str = "Status général des opérations badges Octets";
const CARDS_LEARNT: &str = "VSC NbTotalDeBadgeAppris";
const CARD_ID: &str = "VSC Code_IDE";

#[derive(Default)]
struct Cards {
    isk: String,
    second_algorithm: bool,
    pin: String,
    cards: String,
    card: String,
    /// The UCH took the PIN: cards can be learnt.
    ready: bool,
    status: Option<Status>,
}

fn make() -> Box<dyn Plugin> {
    Box::<Cards>::default()
}

impl Cards {
    fn work_out_pin(&mut self) {
        self.pin = hex_bytes(&self.isk)
            .and_then(|isk| <[u8; 6]>::try_from(isk).ok())
            .map(|isk| hex(&pin(&isk, self.second_algorithm)))
            .unwrap_or_default();
    }

    fn check(&mut self, ecu: &mut Ecu) -> Result<(), Error> {
        let bits = ecu.send(BITS, &[])?;
        let flag = |name| bits.get(name).cloned().flatten().unwrap_or_default();
        let (text, level, ready) = if flag(PIN_OK) == "0" {
            ("PIN not recognised", Level::Bad, false)
        } else if flag(LEARNING_CARDS) == "1" {
            ("PIN accepted: learning cards", Level::Ok, true)
        } else if flag(LEARNING_UCH) == "1" {
            ("PIN accepted: learning the UCH", Level::Ok, true)
        } else {
            ("UCH not ready", Level::Bad, false)
        };
        self.status = Some(Status::new(text, level));
        self.ready = ready;
        let bytes = ecu.send(BYTES, &[])?;
        let value = |name| bytes.get(name).cloned().flatten().unwrap_or_default();
        self.cards = value(CARDS_LEARNT);
        self.card = value(CARD_ID);
        Ok(())
    }
}

impl Plugin for Cards {
    fn view(&self) -> View {
        let toggle = Field {
            kind: Kind::Toggle,
            on_change: Some("pin"),
            ..Field::text(
                "second",
                "Second algorithm",
                self.second_algorithm.to_string(),
            )
        };
        View {
            warning: Some("Untested on cars."),
            hint: None,
            fields: vec![
                Field {
                    on_change: Some("pin"),
                    ..Field::input("isk", "ISK", &self.isk, 12)
                },
                toggle,
                Field::input("pin", "PIN", &self.pin, 12),
                Field::text("cards", "Cards learnt", &self.cards),
                Field::text("card", "Card ID", &self.card),
            ],
            actions: vec![
                Action::danger(
                    "after-sales",
                    "Enter after-sales mode",
                    "Enter after-sales mode with this PIN?",
                ),
                Action::danger("learn", "Learn card", "Learn the card in the reader?")
                    .enabled(self.ready),
                Action::danger("validate", "Validate", "Keep the cards learnt?")
                    .enabled(self.ready),
                Action::new("cancel", "Cancel").enabled(self.ready),
            ],
            status: self.status.clone(),
            // Also keeps the UCH's session open, as ddt4all's timer does.
            poll: Some(("status", 1500)),
        }
    }

    fn open(&mut self, ecu: &mut Ecu) -> Result<(), Error> {
        ecu.session(SESSION, &[])?;
        let reply = ecu.raw(RESERVED)?;
        self.isk = reply.get(19..25).map(hex).unwrap_or_default();
        self.work_out_pin();
        Ok(())
    }

    fn act(
        &mut self,
        action: &str,
        fields: &BTreeMap<String, String>,
        ecu: &mut Ecu,
    ) -> Result<(), Error> {
        let field = |id: &str| {
            fields
                .get(id)
                .map(|v| v.trim().to_uppercase())
                .unwrap_or_default()
        };
        self.isk = field("isk");
        self.second_algorithm = field("second") == "TRUE";
        let done = match action {
            "pin" => {
                self.work_out_pin();
                return Ok(());
            }
            "status" => {
                return self.check(ecu).or_else(|e| {
                    self.status = Some(Status::new(e.to_string(), Level::Bad));
                    self.ready = false;
                    Ok(())
                });
            }
            "after-sales" => {
                self.pin = field("pin");
                let Some(mut pin) = hex_bytes(&self.pin).filter(|pin| pin.len() == 6) else {
                    self.status = Some(Status::new("A PIN has 12 hex digits", Level::Bad));
                    return Ok(());
                };
                // The PIN goes out in the order worked out, as ddt4all sends it;
                // its data is little-endian, so it's given reversed.
                pin.reverse();
                ecu.send(AFTER_SALES, &[(PIN_DATA, &hex(&pin))])
            }
            "learn" => ecu.send(LEARN, &[]),
            "validate" => ecu.send(VALIDATE, &[]),
            "cancel" => ecu.send(CANCEL, &[]),
            _ => return Ok(()),
        };
        if let Err(e) = done {
            self.status = Some(Status::new(e.to_string(), Level::Bad));
        }
        Ok(())
    }

    fn uses(&self) -> Vec<Use> {
        vec![
            (SESSION, vec![]),
            (RESERVED, vec![]),
            (AFTER_SALES, vec![PIN_DATA]),
            (LEARN, vec![]),
            (VALIDATE, vec![]),
            (CANCEL, vec![]),
            (BITS, vec![PIN_OK, LEARNING_CARDS, LEARNING_UCH]),
            (BYTES, vec![CARDS_LEARNT, CARD_ID]),
        ]
    }
}

/// Which bit of the ISK each bit of the PIN comes from (ddt4all `a8_mess`).
const MIX: [usize; 48] = [
    19, 29, 39, 4, 24, 46, 31, 12, 16, 28, 7, 10, 15, 0, 40, 26, 18, 20, 3, 8, 34, 8, 47, 21, 2,
    25, 38, 6, 4, 22, 14, 33, 17, 1, 44, 11, 32, 41, 36, 42, 5, 45, 5, 43, 30, 37, 13, 27,
];

/// The after-sales PIN of a Megane/Scenic II UCH (MC9S12DG256) from its ISK
/// (ddt4all `a8`, or `a8_2` for the second algorithm): each bit is a constant's,
/// flipped by a bit of the ISK.
fn pin(isk: &[u8; 6], second: bool) -> [u8; 6] {
    let base: [u8; 6] = if second {
        [0x10, 0x20, 0x28, 0x10, 0x81, 0x88]
    } else {
        [0x10, 0x20, 0x20, 0x10, 0x81, 0x88]
    };
    let bit = |bytes: &[u8; 6], at: usize| (bytes[at / 8] >> (7 - at % 8)) & 1;
    let mut pin = [0u8; 6];
    for (at, &from) in MIX.iter().enumerate() {
        pin[at / 8] |= (bit(&base, at) ^ bit(isk, from)) << (7 - at % 8);
    }
    pin
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    diag::hex::parse(text).filter(|bytes| !bytes.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn works_out_pins_like_ddt4all() {
        // From ddt4all's a8 and a8_2; the first ISK is its sample reply's.
        let cases = [
            ("8DE8EE1679D3", "6596FF1D0731", "6596F71D0731"),
            ("000000000000", "102020108188", "102028108188"),
            ("FFFFFFFFFFFF", "EFDFDFEF7E77", "EFDFD7EF7E77"),
            ("C2C79879DF38", "B2ED7463EA9F", "B2ED7C63EA9F"),
            ("C88D3ECC9F5E", "ED6CF57CEFDE", "ED6CFD7CEFDE"),
            ("5322014DA10A", "76500842E988", "76500042E988"),
            ("7E343920B035", "8031CA88D87A", "8031C288D87A"),
            ("DF6A39FCD299", "C957C26BE939", "C957CA6BE939"),
        ];
        for (isk, first, second) in cases {
            let isk: [u8; 6] = hex_bytes(isk).unwrap().try_into().unwrap();
            assert_eq!(hex(&pin(&isk, false)), first);
            assert_eq!(hex(&pin(&isk, true)), second);
        }
    }

    #[test]
    fn reads_the_isk_from_the_reserved_frame() {
        let reply = hex_bytes(
            "61AB02FC0D08514C8655540000000000000000 8DE8EE1679D3 C9A7A7CCF6AC0000000000002A",
        )
        .unwrap();
        assert_eq!(reply.get(19..25).map(hex).unwrap(), "8DE8EE1679D3");
    }
}
