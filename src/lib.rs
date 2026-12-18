//! Anonimizza: oscura in modo irreversibile dati personali e riservati in
//! PDF, DOCX e immagini, scrivendo sempre una copia accanto all'originale.
//! Non usa mai la rete.

pub mod docengine;
pub mod gui;
pub mod i18n;
pub mod journal;
pub mod logica;
pub mod settings;
pub mod single_instance;
#[cfg(feature = "testdata")]
pub mod testdata_gen;
