// SPDX-License-Identifier: MIT OR Apache-2.0
//! The robot-dashboard port: its frame, and the same readings, log and
//! controls as the Cellos original.

mod common;

use common::{check_frames, check_script, tree, Example};
use lipos::testing::Harness;
use lipos_examples::*;

const EXAMPLES: &[Example] = &[(
    "robot_dashboard",
    || tree(RobotDashboard::new()),
    (800, 480),
)];

#[test]
fn the_robot_dashboard_draws_its_recorded_frame() {
    check_frames("robot.frames", EXAMPLES);
}

#[test]
fn robot_script_frames_match_on_a_supplied_renderer() {
    check_script(EXAMPLES);
}

/// The simulation of Cellos' `gui/cells/apps/robot-dashboard/src/sim.rs`,
/// unchanged, as the reference the port must match.
struct Reference {
    t: u32,
    battery: f32,
    cpu: f32,
    motor: f32,
    log: Vec<String>,
}

impl Reference {
    fn tick(&mut self) {
        self.t += 1;
        self.battery = (1.0 - self.t as f32 * 0.001).clamp(0.7, 1.0);
        let phase = (self.t % 20) as f32 / 20.0;
        self.cpu = if phase < 0.5 {
            0.1 + phase * 1.6
        } else {
            0.9 - (phase - 0.5) * 1.6
        };
        self.motor = (0.2 + self.t as f32 * 0.003).clamp(0.2, 0.8);
        let t = self.t;
        if t.is_multiple_of(10) {
            self.log.push(format!(
                "t={}s  Battery {:.0}%",
                t / 2,
                self.battery * 100.0
            ));
        }
        if t.is_multiple_of(7) {
            self.log
                .push(format!("t={}s  CPU {:.0}%", t / 2, self.cpu * 100.0));
        }
        if t.is_multiple_of(15) {
            self.log.push(format!(
                "t={}s  Motor {:.0}C",
                t / 2,
                20.0 + self.motor * 80.0
            ));
        }
        if self.log.len() > 200 {
            let extra = self.log.len() - 200;
            self.log.drain(..extra);
        }
    }
}

#[test]
fn readings_and_log_match_the_original_simulation() {
    let ui = RobotDashboard::new();
    let mut h = Harness::new(ui.clone(), (800, 480));
    let mut reference = Reference {
        t: 0,
        battery: 1.0,
        cpu: 0.2,
        motor: 0.2,
        log: Vec::new(),
    };
    // 1000 ticks, ten per frame (the Timer fires once per interval a frame
    // covers): the battery and motor reach their clamps and the log passes
    // its 200-line bound.
    for _ in 0..100 {
        h.advance(5000);
        for _ in 0..10 {
            reference.tick();
        }
        assert_eq!(ui.t.value() as u32, reference.t);
        let close = |a: f32, b: f32| (a - b).abs() < 1e-5;
        assert!(
            close(ui.battery.value(), reference.battery),
            "battery at t={}",
            reference.t
        );
        assert!(
            close(ui.cpu.value(), reference.cpu),
            "cpu at t={}",
            reference.t
        );
        assert!(
            close(ui.motor.value(), reference.motor),
            "motor at t={}",
            reference.t
        );
    }
    let log = ui.log.value();
    let shown: Vec<String> = (0..log.len()).filter_map(|i| log.get(i)).collect();
    assert_eq!(shown.len(), 200);
    assert_eq!(shown, reference.log);
}

#[test]
fn stop_start_and_the_sliders_work_by_pointer() {
    let ui = RobotDashboard::new();
    let mut h = Harness::new(ui.clone(), (800, 480));
    h.frame();
    h.click(443.0, 129.0);
    assert!(!ui.running.value(), "STOP");
    h.click(515.0, 129.0);
    assert!(ui.running.value(), "START");
    h.click(700.0, 57.0);
    assert!(
        ui.speed.value() > 0.7,
        "speed follows the pointer: {}",
        ui.speed.value()
    );
    assert!((ui.gain.value() - 0.3).abs() < 1e-6, "gain untouched");
}
