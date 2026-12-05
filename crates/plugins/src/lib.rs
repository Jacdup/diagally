//! ECU procedures ported from ddt4all's plugins, one module each: UCH, airbag
//! and EPS resets, Megane II key card programming, and ZOE water pump counters.
//!
//! A plugin talks to one ECU through [`Ecu`] and describes its window as a
//! [`View`]. The app shows any view the same way and calls [`Plugin::act`] for
//! its buttons: it knows no plugin. A new plugin is a module and a line in
//! [`all`].

mod ecu;
mod reset;
mod view;

mod ab90_airbag;
mod card_programming;
mod clio3_eps;
mod clio4_eps;
mod laguna2_uch;
mod laguna3_uch;
mod megane2_uch;
mod megane3_airbag;
mod megane3_eps;
mod megane3_uch;
mod rsat4_airbag;
mod zoe_water_pump;

use std::collections::BTreeMap;

pub use ecu::{Ecu, Error};
pub use view::{Action, Field, Kind, Level, Status, View};

/// A plugin as the Utilities menu lists it.
pub struct Info {
    pub id: &'static str,
    pub name: &'static str,
    /// The menu's section, e.g. "Airbag".
    pub group: &'static str,
    /// Name of the ECU definition it works with, as the database files it.
    pub ecu: &'static str,
    pub make: fn() -> Box<dyn Plugin>,
}

/// A request of the ECU definition and the data a plugin reads or writes in it.
pub type Use = (&'static str, Vec<&'static str>);

pub trait Plugin: Send {
    /// The window as it stands.
    fn view(&self) -> View;

    /// Runs when the window opens.
    fn open(&mut self, _ecu: &mut Ecu) -> Result<(), Error> {
        Ok(())
    }

    /// Runs the view's action `action`, given its fields' values by id.
    fn act(
        &mut self,
        action: &str,
        fields: &BTreeMap<String, String>,
        ecu: &mut Ecu,
    ) -> Result<(), Error>;

    /// What it uses of its ECU definition, for tests to check against databases.
    fn uses(&self) -> Vec<Use>;
}

/// Every plugin, in menu order.
pub fn all() -> &'static [Info] {
    &[
        megane2_uch::INFO,
        laguna2_uch::INFO,
        laguna3_uch::INFO,
        megane3_uch::INFO,
        ab90_airbag::INFO,
        megane3_airbag::INFO,
        rsat4_airbag::INFO,
        clio3_eps::INFO,
        clio4_eps::INFO,
        megane3_eps::INFO,
        card_programming::INFO,
        zoe_water_pump::INFO,
    ]
}

/// The plugin with this id.
pub fn find(id: &str) -> Option<&'static Info> {
    all().iter().find(|info| info.id == id)
}

#[cfg(test)]
mod tests;
