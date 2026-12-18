#![forbid(unsafe_code)]
pub mod automation;
pub mod beats;
pub mod brand;
pub mod bus;
pub mod capture;
pub mod channels;
pub mod commands;
pub mod comp;
pub mod comp_drafts;
pub mod correction;
mod decode;
pub mod device;
pub mod edges;
pub mod effects;
pub mod elastic;
pub mod fixture;
pub mod formats;
mod instrument;
pub mod media;
pub mod midi;
pub mod noise;
mod opening;
#[cfg(test)]
mod opening_tests;
mod playing;
pub mod project;
pub mod punch;
#[cfg(test)]
mod region_tests;
pub mod regions;
pub mod render;
pub mod repair;
#[cfg(test)]
mod scratch;
pub mod song;
pub mod storage;
pub mod timing;

pub mod accept;

pub mod check;
mod raster;
pub mod studio;
