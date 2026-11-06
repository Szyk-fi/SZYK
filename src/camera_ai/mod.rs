//! On-device AI vision for the camera apps (Gesture, Face, Crowd, Color/Motion). See docs/CAMERA_AI.md.
#![allow(dead_code)]

pub mod analysis;
pub mod bank;
pub mod camapp;
pub mod camlook;
pub mod faces;
pub mod frame;
pub mod gestures;
pub mod hands;
pub mod hub;
pub mod nets;
pub mod people;
pub mod scene;
pub mod source;
#[cfg(test)]
mod vision_tests;
#[cfg(test)]
mod app_tests;
